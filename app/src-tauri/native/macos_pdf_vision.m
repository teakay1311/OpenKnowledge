#import <Foundation/Foundation.h>
#import <PDFKit/PDFKit.h>
#import <Vision/Vision.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <math.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static char *kb_dup_json(NSDictionary *dict) {
    NSError *err = nil;
    NSData *data = [NSJSONSerialization dataWithJSONObject:dict options:0 error:&err];
    if (!data || err) {
        const char *fallback = "{\"status\":\"error\",\"error\":\"json_encode_failed\"}";
        return strdup(fallback);
    }
    char *out = (char *)malloc(data.length + 1);
    if (!out) return NULL;
    memcpy(out, data.bytes, data.length);
    out[data.length] = '\0';
    return out;
}

static CGImageRef kb_render_pdf_page_cgimage(PDFPage *page, CGFloat dpi) {
    CGRect mediaBox = [page boundsForBox:kPDFDisplayBoxMediaBox];
    if (!isfinite(mediaBox.origin.x) || !isfinite(mediaBox.origin.y) ||
        !isfinite(mediaBox.size.width) || !isfinite(mediaBox.size.height) ||
        mediaBox.size.width <= 0 || mediaBox.size.height <= 0) {
        return NULL;
    }
    CGAffineTransform transform = [page transformForBox:kPDFDisplayBoxMediaBox];
    CGRect layout = CGRectApplyAffineTransform(mediaBox, transform);
    if (!isfinite(layout.origin.x) || !isfinite(layout.origin.y) ||
        !isfinite(layout.size.width) || !isfinite(layout.size.height) ||
        layout.size.width <= 0 || layout.size.height <= 0) return NULL;
    CGFloat scale = dpi / 72.0;
    if (!isfinite(scale) || scale < 0.5) scale = 0.5;
    if (scale > 4.0) scale = 4.0;

    // Enforce per-axis cap (8192px) and max 12M pixels/tile safety cap BEFORE rounding (H-16)
    const CGFloat maxDim = 8192.0;
    const CGFloat maxPixels = 12000000.0;
    if (layout.size.width * scale > maxDim) {
        scale = maxDim / layout.size.width;
    }
    if (layout.size.height * scale > maxDim) {
        scale = maxDim / layout.size.height;
    }
    CGFloat rawW = fmax(1.0, layout.size.width * scale);
    CGFloat rawH = fmax(1.0, layout.size.height * scale);
    if (rawW * rawH > maxPixels) {
        CGFloat factor = sqrt(maxPixels / (rawW * rawH));
        scale *= factor;
    }

    double wD = fmax(1.0, fmin(maxDim, floor(layout.size.width * scale)));
    double hD = fmax(1.0, fmin(maxDim, floor(layout.size.height * scale)));
    size_t width = (size_t)wD;
    size_t height = (size_t)hD;
    if (width == 0 || height == 0 || width > SIZE_MAX / 4 ||
        (uint64_t)width * (uint64_t)height > 12000000ULL) {
        return NULL;
    }

    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGContextRef ctx = CGBitmapContextCreate(
        NULL,
        width,
        height,
        8,
        width * 4,
        cs,
        kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big
    );
    CGColorSpaceRelease(cs);
    if (!ctx) return NULL;

    @try {
    // White paper background
    CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
    CGContextFillRect(ctx, CGRectMake(0, 0, width, height));

    CGContextSaveGState(ctx);
    CGContextScaleCTM(ctx, scale, scale);
    CGContextTranslateCTM(ctx, -layout.origin.x, -layout.origin.y);
    [page drawWithBox:kPDFDisplayBoxMediaBox toContext:ctx];
    CGContextRestoreGState(ctx);

    return CGBitmapContextCreateImage(ctx);
    } @finally {
        CGContextRelease(ctx);
    }
}

typedef struct {
    CGPDFOperatorTableRef operators;
    unsigned int remainingStreams;
    unsigned int depth;
    bool hasImage;
    bool unknown;
} KBPDFScan;

typedef struct {
    CGPDFContentStreamRef owner;
    CGPDFObjectRef object;
} KBPDFPattern;

typedef struct {
    KBPDFPattern fill;
    KBPDFPattern stroke;
    CGPDFInteger textMode;
    CGAffineTransform transform;
    CGRect clip;
    bool transformKnown;
} KBPDFPaint;

typedef struct {
    CGRect bounds;
    bool hasCurrentPoint;
    bool hasSegments;
    bool uncertain;
    bool pendingClip;
} KBPDFPath;

typedef struct {
    KBPDFScan *probe;
    KBPDFPaint paint;
    KBPDFPath path;
    KBPDFPaint saved[128];
    unsigned int savedCount;
    KBPDFPattern imageFreePatterns[128];
    unsigned int imageFreeCount;
} KBPDFStreamScan;

static void kb_scan_contents(CGPDFContentStreamRef content, KBPDFScan *probe, KBPDFPaint paint);

static void kb_scan_child_stream(CGPDFStreamRef stream, CGPDFDictionaryRef dict,
                                 CGPDFContentStreamRef parent, KBPDFScan *probe, KBPDFPaint paint) {
    if (probe->depth >= 16 || probe->remainingStreams == 0) {
        probe->unknown = true;
        return;
    }
    probe->remainingStreams--;
    CGPDFDictionaryRef resources = NULL;
    (void)CGPDFDictionaryGetDictionary(dict, "Resources", &resources);
    CGPDFContentStreamRef child = CGPDFContentStreamCreateWithStream(stream, resources, parent);
    if (!child) {
        probe->unknown = true;
        return;
    }
    probe->depth++;
    kb_scan_contents(child, probe, paint);
    probe->depth--;
    CGPDFContentStreamRelease(child);
}

static void kb_scan_inline_image(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    ((KBPDFStreamScan *)info)->probe->hasImage = true;
}

static void kb_scan_xobject(CGPDFScannerRef scanner, void *info) {
    KBPDFStreamScan *state = info;
    KBPDFScan *probe = state->probe;
    if (probe->hasImage || probe->unknown) return;
    const char *name = NULL;
    if (!CGPDFScannerPopName(scanner, &name)) {
        probe->unknown = true;
        return;
    }
    CGPDFContentStreamRef parent = CGPDFScannerGetContentStream(scanner);
    CGPDFObjectRef object = CGPDFContentStreamGetResource(parent, "XObject", name);
    CGPDFStreamRef stream = NULL;
    if (!object || !CGPDFObjectGetValue(object, kCGPDFObjectTypeStream, &stream) || !stream) {
        probe->unknown = true;
        return;
    }
    CGPDFDictionaryRef dict = CGPDFStreamGetDictionary(stream);
    const char *subtype = NULL;
    if (!CGPDFDictionaryGetName(dict, "Subtype", &subtype)) {
        probe->unknown = true;
    } else if (strcmp(subtype, "Image") == 0) {
        probe->hasImage = true;
    } else if (strcmp(subtype, "Form") == 0) {
        kb_scan_child_stream(stream, dict, parent, probe, state->paint);
    } else {
        probe->unknown = true;
    }
}

static KBPDFPattern kb_selected_pattern(CGPDFScannerRef scanner) {
    const char *name = NULL;
    if (!CGPDFScannerPopName(scanner, &name)) return (KBPDFPattern){0};
    CGPDFContentStreamRef owner = CGPDFScannerGetContentStream(scanner);
    return (KBPDFPattern){owner, CGPDFContentStreamGetResource(owner, "Pattern", name)};
}

static void kb_scan_painted_pattern(KBPDFPattern pattern, KBPDFStreamScan *state) {
    KBPDFScan *probe = state->probe;
    if (!pattern.owner || probe->hasImage || probe->unknown) return;
    CGPDFObjectRef object = pattern.object;
    for (unsigned int i = 0; i < state->imageFreeCount; i++) {
        const KBPDFPattern seen = state->imageFreePatterns[i];
        if (seen.owner == pattern.owner && seen.object == object) return;
    }
    CGPDFStreamRef stream = NULL;
    CGPDFDictionaryRef dict = NULL;
    CGPDFInteger patternType = 0;
    if (object && CGPDFObjectGetValue(object, kCGPDFObjectTypeStream, &stream) && stream) {
        dict = CGPDFStreamGetDictionary(stream);
        if (CGPDFDictionaryGetInteger(dict, "PatternType", &patternType) && patternType == 1) {
            kb_scan_child_stream(stream, dict, pattern.owner, probe, (KBPDFPaint){0});
            // Memoize only completed image-free scans within this stream's lifetime.
            if (!probe->hasImage && !probe->unknown &&
                state->imageFreeCount < sizeof(state->imageFreePatterns) / sizeof(state->imageFreePatterns[0])) {
                state->imageFreePatterns[state->imageFreeCount++] = pattern;
            }
            return;
        }
    } else if (object && CGPDFObjectGetValue(object, kCGPDFObjectTypeDictionary, &dict)) {
        CGPDFObjectRef shading = NULL;
        if (CGPDFDictionaryGetInteger(dict, "PatternType", &patternType) && patternType == 2 &&
            CGPDFDictionaryGetObject(dict, "Shading", &shading) && shading) {
            CGPDFObjectType type = CGPDFObjectGetType(shading);
            if (type == kCGPDFObjectTypeDictionary || type == kCGPDFObjectTypeStream) return;
        }
    }
    probe->unknown = true;
}

static void kb_select_fill_pattern(CGPDFScannerRef scanner, void *info) {
    ((KBPDFStreamScan *)info)->paint.fill = kb_selected_pattern(scanner);
}

static void kb_select_stroke_pattern(CGPDFScannerRef scanner, void *info) {
    ((KBPDFStreamScan *)info)->paint.stroke = kb_selected_pattern(scanner);
}

static void kb_clear_fill_pattern(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    ((KBPDFStreamScan *)info)->paint.fill = (KBPDFPattern){0};
}

static void kb_clear_stroke_pattern(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    ((KBPDFStreamScan *)info)->paint.stroke = (KBPDFPattern){0};
}

static void kb_save_paint(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    KBPDFStreamScan *state = info;
    if (state->probe->hasImage || state->probe->unknown) return;
    if (state->savedCount == sizeof(state->saved) / sizeof(state->saved[0])) {
        state->probe->unknown = true;
        return;
    }
    state->saved[state->savedCount++] = state->paint;
}

static void kb_restore_paint(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    KBPDFStreamScan *state = info;
    if (state->savedCount) state->paint = state->saved[--state->savedCount];
}

// The path and clip use conservative bounds in the stream's initial coordinate space.
static bool kb_pop_reals(CGPDFScannerRef scanner, CGPDFReal *values, size_t count) {
    while (count) {
        count--;
        if (!CGPDFScannerPopNumber(scanner, &values[count]) || !isfinite(values[count])) return false;
    }
    return true;
}

static void kb_concat_transform(CGPDFScannerRef scanner, void *info) {
    KBPDFStreamScan *state = info;
    CGPDFReal values[6];
    if (!kb_pop_reals(scanner, values, 6)) {
        state->paint.transformKnown = false;
        return;
    }
    CGAffineTransform next = CGAffineTransformMake(values[0], values[1], values[2], values[3], values[4], values[5]);
    state->paint.transform = CGAffineTransformConcat(next, state->paint.transform);
}

static void kb_include_path_point(KBPDFStreamScan *state, CGFloat x, CGFloat y) {
    if (state->path.uncertain) return;
    CGPoint point = CGPointApplyAffineTransform(CGPointMake(x, y), state->paint.transform);
    if (!state->paint.transformKnown || !isfinite(point.x) || !isfinite(point.y)) {
        state->path.uncertain = true;
        return;
    }
    CGRect bounds = state->path.bounds;
    if (CGRectIsNull(bounds)) {
        state->path.bounds = CGRectMake(point.x, point.y, 0, 0);
        return;
    }
    CGFloat left = fmin(CGRectGetMinX(bounds), point.x);
    CGFloat top = fmin(CGRectGetMinY(bounds), point.y);
    CGFloat width = fmax(CGRectGetMaxX(bounds), point.x) - left;
    CGFloat height = fmax(CGRectGetMaxY(bounds), point.y) - top;
    if (!isfinite(width) || !isfinite(height)) {
        state->path.uncertain = true;
        return;
    }
    state->path.bounds = CGRectMake(left, top, width, height);
}

static void kb_move_path(CGPDFScannerRef scanner, void *info) {
    KBPDFStreamScan *state = info;
    CGPDFReal point[2];
    if (!kb_pop_reals(scanner, point, 2)) {
        state->path.uncertain = true;
        return;
    }
    state->path.hasCurrentPoint = true;
    kb_include_path_point(state, point[0], point[1]);
}

static void kb_path_segment(CGPDFScannerRef scanner, KBPDFStreamScan *state, size_t pointCount) {
    CGPDFReal points[6];
    if (!kb_pop_reals(scanner, points, pointCount * 2) || !state->path.hasCurrentPoint) {
        state->path.uncertain = true;
        return;
    }
    state->path.hasSegments = true;
    for (size_t i = 0; i < pointCount; i++) {
        kb_include_path_point(state, points[i * 2], points[i * 2 + 1]);
    }
}

static void kb_line_path(CGPDFScannerRef scanner, void *info) {
    kb_path_segment(scanner, info, 1);
}

static void kb_curve_path(CGPDFScannerRef scanner, void *info) {
    kb_path_segment(scanner, info, 3);
}

static void kb_curve_path_two_points(CGPDFScannerRef scanner, void *info) {
    // For v/y, the implicit control point is an endpoint already in the bounds.
    kb_path_segment(scanner, info, 2);
}

static void kb_rect_path(CGPDFScannerRef scanner, void *info) {
    KBPDFStreamScan *state = info;
    CGPDFReal rect[4];
    if (!kb_pop_reals(scanner, rect, 4)) {
        state->path.uncertain = true;
        return;
    }
    state->path.hasCurrentPoint = true;
    state->path.hasSegments = true;
    CGFloat x = rect[0], y = rect[1];
    CGFloat right = x + rect[2], bottom = y + rect[3];
    kb_include_path_point(state, x, y);
    kb_include_path_point(state, right, y);
    kb_include_path_point(state, right, bottom);
    kb_include_path_point(state, x, bottom);
}

static void kb_close_path(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    KBPDFStreamScan *state = info;
    // Closing a single-point subpath can still paint a dot with a round stroke cap.
    if (state->path.hasCurrentPoint) state->path.hasSegments = true;
}

static void kb_clip_after_path(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    ((KBPDFStreamScan *)info)->path.pendingClip = true;
}

static bool kb_bounds_disjoint(CGRect a, CGRect b) {
    return CGRectGetMaxX(a) < CGRectGetMinX(b) || CGRectGetMaxX(b) < CGRectGetMinX(a) ||
           CGRectGetMaxY(a) < CGRectGetMinY(b) || CGRectGetMaxY(b) < CGRectGetMinY(a);
}

static void kb_finish_path(KBPDFStreamScan *state, bool fill, bool stroke) {
    KBPDFPath path = state->path;
    CGRect clip = state->paint.clip;
    if (!CGRectIsNull(clip) && (path.hasSegments || path.uncertain)) {
        // Stroke can extend beyond the path bounds due to its width, cap and join.
        if (stroke) kb_scan_painted_pattern(state->paint.stroke, state);
        bool fillOutside = !path.uncertain && !CGRectIsInfinite(clip) &&
                           kb_bounds_disjoint(path.bounds, clip);
        if (fill && !fillOutside) kb_scan_painted_pattern(state->paint.fill, state);
    }

    // W/W* changes clipping after the painting operation that ends this path.
    if (path.pendingClip && !path.uncertain && path.hasSegments &&
        !CGRectIsEmpty(path.bounds) && !CGRectIsNull(clip)) {
        if (CGRectIsInfinite(clip)) {
            state->paint.clip = path.bounds;
        } else {
            state->paint.clip = CGRectIntersection(clip, path.bounds);
        }
    }
    state->path = (KBPDFPath){ .bounds = CGRectNull };
}

static void kb_paint_fill(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    kb_finish_path(info, true, false);
}

static void kb_paint_stroke(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    kb_finish_path(info, false, true);
}

static void kb_paint_both(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    kb_finish_path(info, true, true);
}

static void kb_close_and_stroke(CGPDFScannerRef scanner, void *info) {
    kb_close_path(scanner, info);
    kb_paint_stroke(scanner, info);
}

static void kb_close_and_paint(CGPDFScannerRef scanner, void *info) {
    kb_close_path(scanner, info);
    kb_paint_both(scanner, info);
}

static void kb_end_path(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    kb_finish_path(info, false, false);
}

static void kb_set_text_mode(CGPDFScannerRef scanner, void *info) {
    KBPDFStreamScan *state = info;
    (void)CGPDFScannerPopInteger(scanner, &state->paint.textMode);
}

static void kb_paint_text(CGPDFScannerRef scanner, void *info) {
    (void)scanner;
    KBPDFStreamScan *state = info;
    if (CGRectIsNull(state->paint.clip)) return;
    // Modes 4–7 are the same paint modes as 0–3, with clipping added.
    CGPDFInteger mode = state->paint.textMode % 4;
    if (mode == 0 || mode == 2) kb_scan_painted_pattern(state->paint.fill, state);
    if (mode == 1 || mode == 2) kb_scan_painted_pattern(state->paint.stroke, state);
}

static void kb_register_scan_operators(CGPDFOperatorTableRef operators) {
    const struct { const char *name; CGPDFOperatorCallback callback; } entries[] = {
        {"Do", kb_scan_xobject}, {"BI", kb_scan_inline_image}, {"EI", kb_scan_inline_image},
        {"q", kb_save_paint}, {"Q", kb_restore_paint}, {"cm", kb_concat_transform},
        {"m", kb_move_path}, {"l", kb_line_path}, {"re", kb_rect_path}, {"h", kb_close_path},
        {"c", kb_curve_path}, {"v", kb_curve_path_two_points}, {"y", kb_curve_path_two_points},
        {"W", kb_clip_after_path}, {"W*", kb_clip_after_path}, {"n", kb_end_path},
        {"scn", kb_select_fill_pattern}, {"SCN", kb_select_stroke_pattern},
        {"cs", kb_clear_fill_pattern}, {"sc", kb_clear_fill_pattern},
        {"g", kb_clear_fill_pattern}, {"rg", kb_clear_fill_pattern}, {"k", kb_clear_fill_pattern},
        {"CS", kb_clear_stroke_pattern}, {"SC", kb_clear_stroke_pattern},
        {"G", kb_clear_stroke_pattern}, {"RG", kb_clear_stroke_pattern}, {"K", kb_clear_stroke_pattern},
        {"f", kb_paint_fill}, {"F", kb_paint_fill}, {"f*", kb_paint_fill},
        {"S", kb_paint_stroke}, {"s", kb_close_and_stroke},
        {"B", kb_paint_both}, {"B*", kb_paint_both}, {"b", kb_close_and_paint}, {"b*", kb_close_and_paint},
        {"Tr", kb_set_text_mode},
        {"Tj", kb_paint_text}, {"TJ", kb_paint_text}, {"'", kb_paint_text}, {"\"", kb_paint_text},
    };
    for (size_t i = 0; i < sizeof(entries) / sizeof(entries[0]); i++) {
        CGPDFOperatorTableSetCallback(operators, entries[i].name, entries[i].callback);
    }
}

static void kb_scan_contents(CGPDFContentStreamRef content, KBPDFScan *probe, KBPDFPaint paint) {
    // Child forms inherit paint styles; their geometry starts in their own coordinates.
    paint.transform = CGAffineTransformIdentity;
    paint.clip = CGRectInfinite;
    paint.transformKnown = true;
    KBPDFStreamScan state = { .probe = probe, .paint = paint, .path = { .bounds = CGRectNull } };
    CGPDFScannerRef scanner = CGPDFScannerCreate(content, probe->operators, &state);
    if (!scanner || !CGPDFScannerScan(scanner)) probe->unknown = true;
    if (scanner) CGPDFScannerRelease(scanner);
}

static NSArray *kb_native_lines(PDFPage *page) {
    PDFSelection *all = [page selectionForRange:NSMakeRange(0, page.numberOfCharacters)];
    CGRect media = [page boundsForBox:kPDFDisplayBoxMediaBox];
    CGAffineTransform transform = [page transformForBox:kPDFDisplayBoxMediaBox];
    CGRect layout = CGRectApplyAffineTransform(media, transform);
    if (CGRectIsEmpty(layout)) return @[];
    NSMutableArray *lines = [NSMutableArray array];
    for (PDFSelection *line in [all selectionsByLine]) {
        NSString *text = line.string;
        CGRect bounds = CGRectApplyAffineTransform([line boundsForPage:page], transform);
        if (text.length == 0 || CGRectIsEmpty(bounds)) continue;
        CGFloat x0 = (CGRectGetMinX(bounds) - CGRectGetMinX(layout)) / layout.size.width;
        CGFloat x1 = (CGRectGetMaxX(bounds) - CGRectGetMinX(layout)) / layout.size.width;
        CGFloat y0 = (CGRectGetMaxY(layout) - CGRectGetMaxY(bounds)) / layout.size.height;
        CGFloat y1 = (CGRectGetMaxY(layout) - CGRectGetMinY(bounds)) / layout.size.height;
        if (isfinite(x0) && isfinite(x1) && isfinite(y0) && isfinite(y1)) {
            [lines addObject:@{@"text": text, @"rect": @[@(x0), @(y0), @(x1), @(y1)]}];
        }
    }
    return lines;
}

static NSArray *kb_run_vision_ocr(CGImageRef cgImage) {
    if (!cgImage) return nil;
    NSMutableArray *blocks = [NSMutableArray array];

    VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
    request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
    request.usesLanguageCorrection = YES;
    request.recognitionLanguages = @[@"vi-VN", @"en-US"];

    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:cgImage options:@{}];
    NSError *err = nil;
    BOOL ok = [handler performRequests:@[request] error:&err];
    if (!ok || err) {
        return nil;
    }

    for (VNRecognizedTextObservation *obs in request.results) {
        NSArray<VNRecognizedText *> *cands = [obs topCandidates:1];
        if (cands.count == 0) continue;
        VNRecognizedText *top = cands[0];
        NSString *txt = [top.string stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
        if (txt.length == 0) continue;

        // Vision boundingBox is bottom-left normalized [0..1]; convert to top-left [x0, y0, x1, y1]
        CGRect bb = obs.boundingBox;
        double x0 = fmax(0.0, fmin(1.0, bb.origin.x));
        double y0 = fmax(0.0, fmin(1.0, 1.0 - (bb.origin.y + bb.size.height)));
        double x1 = fmax(x0 + 0.0001, fmin(1.0, bb.origin.x + bb.size.width));
        double y1 = fmax(y0 + 0.0001, fmin(1.0, 1.0 - bb.origin.y));

        [blocks addObject:@{
            @"text": txt,
            @"confidence": @(top.confidence),
            @"rect": @[@(x0), @(y0), @(x1), @(y1)]
        }];
    }
    return blocks;
}

char *kb_pdf_extract_json(
    const char *path_utf8,
    const char *password_utf8,
    int run_ocr_if_needed,
    double dpi,
    const volatile int *cancel_flag
) {
    @autoreleasepool {
        @try {
            if (!path_utf8) {
                return kb_dup_json(@{@"status": @"error", @"error": @"null_path"});
            }
            NSString *pathStr = [NSString stringWithUTF8String:path_utf8];
            if (!pathStr) {
                return kb_dup_json(@{@"status": @"error", @"error": @"invalid_utf8_path"});
            }
            NSURL *url = [NSURL fileURLWithPath:pathStr];
            PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
            if (!doc) {
                return kb_dup_json(@{@"status": @"error", @"error": @"pdf_open_failed"});
            }

            if (doc.isLocked) {
                if (!password_utf8 || strlen(password_utf8) == 0) {
                    return kb_dup_json(@{@"status": @"password_required", @"page_count": @(doc.pageCount)});
                }
                NSString *pw = [NSString stringWithUTF8String:password_utf8];
                if (!pw) {
                    return kb_dup_json(@{@"status": @"password_invalid", @"page_count": @(doc.pageCount)});
                }
                BOOL unlocked = [doc unlockWithPassword:pw];
                if (!unlocked) {
                    return kb_dup_json(@{@"status": @"password_invalid", @"page_count": @(doc.pageCount)});
                }
            }

            NSUInteger count = doc.pageCount;
            NSMutableArray *pages = [NSMutableArray arrayWithCapacity:count];
            CGFloat safeDpi = (isfinite(dpi) && dpi >= 72.0 && dpi <= 300.0) ? (CGFloat)dpi : 200.0;

            CGPDFOperatorTableRef operators = run_ocr_if_needed ? CGPDFOperatorTableCreate() : NULL;
            if (operators) kb_register_scan_operators(operators);
            BOOL cancelled = NO;
            @try {
            for (NSUInteger i = 0; i < count; i++) {
                if (cancel_flag && __atomic_load_n(cancel_flag, __ATOMIC_RELAXED) != 0) {
                    cancelled = YES;
                    break;
                }
                @autoreleasepool {
                    PDFPage *page = [doc pageAtIndex:i];
                    NSString *nativeRaw = page.string ?: @"";
                    NSString *trimmed = [nativeRaw stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
                    KBPDFScan probe = { .operators = operators, .remainingStreams = 128 };
                    if (run_ocr_if_needed && trimmed.length > 0) {
                        CGPDFPageRef pageRef = page.pageRef;
                        CGPDFContentStreamRef content = pageRef && operators ? CGPDFContentStreamCreateWithPage(pageRef) : NULL;
                        if (content) {
                            kb_scan_contents(content, &probe, (KBPDFPaint){0});
                            CGPDFContentStreamRelease(content);
                        } else {
                            probe.unknown = true;
                        }
                    }
                    BOOL needsOcr = run_ocr_if_needed && (trimmed.length == 0 || probe.hasImage || probe.unknown);
                    NSArray *ocrBlocks = @[];
                    NSArray *nativeLines = @[];
                    BOOL ocrFailed = NO;

                    if (needsOcr) {
                        if (cancel_flag && __atomic_load_n(cancel_flag, __ATOMIC_RELAXED) != 0) {
                            cancelled = YES;
                            break;
                        }
                        CGImageRef cg = kb_render_pdf_page_cgimage(page, safeDpi);
                        if (cg) {
                            @try {
                                ocrBlocks = kb_run_vision_ocr(cg);
                            } @finally {
                                CGImageRelease(cg);
                            }
                        }
                        ocrFailed = !cg || !ocrBlocks || (probe.unknown && ocrBlocks.count == 0);
                        if (ocrBlocks.count > 0 && trimmed.length > 0) nativeLines = kb_native_lines(page);
                    }

                    [pages addObject:@{
                        @"page": @(i + 1),
                        @"native_text": nativeRaw,
                        @"native_lines": nativeLines,
                        @"ocr_used": @(needsOcr),
                        @"ocr_failed": @(ocrFailed),
                        @"ocr_blocks": ocrBlocks ?: @[]
                    }];
                }
            }

            } @finally {
                if (operators) CGPDFOperatorTableRelease(operators);
            }

            if (cancelled) {
                return kb_dup_json(@{@"status": @"cancelled"});
            }

            return kb_dup_json(@{
                @"status": @"ok",
                @"page_count": @(count),
                @"pages": pages
            });
        } @catch (NSException *ex) {
            NSString *reason = ex.reason ?: @"objc_exception";
            return kb_dup_json(@{@"status": @"error", @"error": reason});
        }
    }
}

static PDFDocument *kb_open_page_document(const char *path_utf8, const char *password_utf8, unsigned int page_1based, int *out_status) {
    if (!path_utf8 || page_1based == 0) return nil;

    NSString *pathStr = [NSString stringWithUTF8String:path_utf8];
    if (!pathStr) return nil;
    NSURL *url = [NSURL fileURLWithPath:pathStr];
    PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
    if (!doc) return nil;

    if (doc.isLocked) {
        if (!password_utf8 || !password_utf8[0]) {
            if (out_status) *out_status = 1;
            return nil;
        }
        NSString *pw = [NSString stringWithUTF8String:password_utf8];
        if (!pw || ![doc unlockWithPassword:pw]) {
            if (out_status) *out_status = 2;
            return nil;
        }
    }

    if (page_1based > doc.pageCount) return nil;
    return doc;
}

char *kb_pdf_page_text(const char *path, const char *password, unsigned int number, int *out_status) {
    @autoreleasepool {
        @try {
            *out_status = 3;
            PDFDocument *doc = kb_open_page_document(path, password, number, out_status);
            if (!doc) return NULL;
            NSString *text = [doc pageAtIndex:number - 1].string ?: @"";
            return kb_dup_json(@{@"text": text});
        } @catch (NSException *ex) {
            return NULL;
        }
    }
}

unsigned char *kb_pdf_render_page_png(
    const char *path_utf8,
    const char *password_utf8,
    unsigned int page_1based,
    double scale_percent,
    size_t *out_len,
    int *out_status
) {
    @autoreleasepool {
        @try {
            if (out_len) *out_len = 0;
            if (out_status) *out_status = 3;
            PDFDocument *doc = kb_open_page_document(path_utf8, password_utf8, page_1based, out_status);
            if (!doc) return NULL;
            PDFPage *page = [doc pageAtIndex:page_1based - 1];
            CGFloat dpi = isfinite(scale_percent) ? (144.0 * (CGFloat)(scale_percent / 100.0)) : 144.0;
            if (dpi < 72.0) dpi = 72.0;
            if (dpi > 288.0) dpi = 288.0;

            CGImageRef cg = kb_render_pdf_page_cgimage(page, dpi);
            if (!cg) return NULL;

            NSMutableData *pngData = [NSMutableData data];
            CGImageDestinationRef dest = CGImageDestinationCreateWithData(
                (__bridge CFMutableDataRef)pngData,
                (__bridge CFStringRef)UTTypePNG.identifier,
                1,
                NULL
            );
            if (!dest) {
                CGImageRelease(cg);
                return NULL;
            }
            CGImageDestinationAddImage(dest, cg, NULL);
            BOOL finalized = CGImageDestinationFinalize(dest);
            CFRelease(dest);
            CGImageRelease(cg);

            if (!finalized || pngData.length == 0) return NULL;

            unsigned char *buf = (unsigned char *)malloc(pngData.length);
            if (!buf) return NULL;
            memcpy(buf, pngData.bytes, pngData.length);
            if (out_len) *out_len = pngData.length;
            if (out_status) *out_status = 0;
            return buf;
        } @catch (NSException *ex) {
            (void)ex;
            if (out_len) *out_len = 0;
            return NULL;
        }
    }
}

void kb_free_c_string(char *ptr) {
    if (ptr) free(ptr);
}

void kb_free_bytes(unsigned char *ptr) {
    if (ptr) free(ptr);
}
