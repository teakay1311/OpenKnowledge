#import <Foundation/Foundation.h>
#import <PDFKit/PDFKit.h>
#import <Vision/Vision.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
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
    if (mediaBox.size.width <= 0 || mediaBox.size.height <= 0) {
        return NULL;
    }
    CGFloat scale = dpi / 72.0;
    if (scale < 0.5) scale = 0.5;
    if (scale > 4.0) scale = 4.0;

    // Enforce max 12M pixels/tile safety cap (Spec B §3)
    CGFloat rawW = mediaBox.size.width * scale;
    CGFloat rawH = mediaBox.size.height * scale;
    CGFloat maxPixels = 12000000.0;
    if (rawW * rawH > maxPixels) {
        CGFloat factor = sqrt(maxPixels / (rawW * rawH));
        scale *= factor;
    }

    size_t width = (size_t)fmax(1.0, round(mediaBox.size.width * scale));
    size_t height = (size_t)fmax(1.0, round(mediaBox.size.height * scale));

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

    // White paper background
    CGContextSetRGBFillColor(ctx, 1.0, 1.0, 1.0, 1.0);
    CGContextFillRect(ctx, CGRectMake(0, 0, width, height));

    CGContextSaveGState(ctx);
    CGContextScaleCTM(ctx, scale, scale);
    CGContextTranslateCTM(ctx, -mediaBox.origin.x, -mediaBox.origin.y);
    [page drawWithBox:kPDFDisplayBoxMediaBox toContext:ctx];
    CGContextRestoreGState(ctx);

    CGImageRef img = CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    return img;
}

static NSArray *kb_run_vision_ocr(CGImageRef cgImage) {
    if (!cgImage) return @[];
    NSMutableArray *blocks = [NSMutableArray array];

    VNRecognizeTextRequest *request = [[VNRecognizeTextRequest alloc] init];
    request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
    request.usesLanguageCorrection = YES;
    request.recognitionLanguages = @[@"vi-VN", @"en-US"];

    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:cgImage options:@{}];
    NSError *err = nil;
    BOOL ok = [handler performRequests:@[request] error:&err];
    if (!ok || err) {
        return @[];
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
    double dpi
) {
    @autoreleasepool {
        if (!path_utf8) {
            return kb_dup_json(@{@"status": @"error", @"error": @"null_path"});
        }
        NSString *pathStr = [NSString stringWithUTF8String:path_utf8];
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
            BOOL unlocked = [doc unlockWithPassword:pw];
            if (!unlocked) {
                return kb_dup_json(@{@"status": @"password_invalid", @"page_count": @(doc.pageCount)});
            }
        }

        NSUInteger count = doc.pageCount;
        NSMutableArray *pages = [NSMutableArray arrayWithCapacity:count];
        CGFloat safeDpi = (dpi >= 72.0 && dpi <= 300.0) ? (CGFloat)dpi : 200.0;

        for (NSUInteger i = 0; i < count; i++) {
            PDFPage *page = [doc pageAtIndex:i];
            NSString *nativeRaw = page.string ?: @"";
            NSString *trimmed = [nativeRaw stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
            BOOL needsOcr = (run_ocr_if_needed != 0) && (trimmed.length < 24);
            NSArray *ocrBlocks = @[];

            if (needsOcr) {
                CGImageRef cg = kb_render_pdf_page_cgimage(page, safeDpi);
                if (cg) {
                    ocrBlocks = kb_run_vision_ocr(cg);
                    CGImageRelease(cg);
                }
            }

            [pages addObject:@{
                @"page": @(i + 1),
                @"native_text": nativeRaw,
                @"ocr_used": @(needsOcr),
                @"ocr_blocks": ocrBlocks
            }];
        }

        return kb_dup_json(@{
            @"status": @"ok",
            @"page_count": @(count),
            @"pages": pages
        });
    }
}

unsigned char *kb_pdf_render_page_png(
    const char *path_utf8,
    const char *password_utf8,
    unsigned int page_1based,
    double scale_percent,
    size_t *out_len
) {
    @autoreleasepool {
        if (out_len) *out_len = 0;
        if (!path_utf8 || page_1based == 0) return NULL;

        NSString *pathStr = [NSString stringWithUTF8String:path_utf8];
        NSURL *url = [NSURL fileURLWithPath:pathStr];
        PDFDocument *doc = [[PDFDocument alloc] initWithURL:url];
        if (!doc) return NULL;

        if (doc.isLocked) {
            if (!password_utf8) return NULL;
            NSString *pw = [NSString stringWithUTF8String:password_utf8];
            if (![doc unlockWithPassword:pw]) return NULL;
        }

        if (page_1based > doc.pageCount) return NULL;
        PDFPage *page = [doc pageAtIndex:(page_1based - 1)];
        CGFloat dpi = 144.0 * (CGFloat)(scale_percent / 100.0);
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
        return buf;
    }
}

void kb_free_c_string(char *ptr) {
    if (ptr) free(ptr);
}

void kb_free_bytes(unsigned char *ptr) {
    if (ptr) free(ptr);
}
