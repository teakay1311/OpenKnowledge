#import <AppKit/AppKit.h>
#include "../native/macos_pdf_vision.m"

@interface CheckedPage : PDFPage
@property CGRect bounds;
@property BOOL throws;
@property CGContextRef retainedContext;
@end
@implementation CheckedPage
- (CGRect)boundsForBox:(PDFDisplayBox)box { return self.bounds; }
- (CGAffineTransform)transformForBox:(PDFDisplayBox)box { return CGAffineTransformIdentity; }
- (void)drawWithBox:(PDFDisplayBox)box toContext:(CGContextRef)ctx {
    if (self.throws) {
        self.retainedContext = CGContextRetain(ctx);
        [NSException raise:@"drawing probe" format:@"injected draw failure"];
    }
}
@end
int main(void) { @autoreleasepool {
    CheckedPage *page = [CheckedPage new]; int errors = 0;
    CGSize cases[] = {CGSizeMake(4000,3000), CGSizeMake(4000.6,2999.7), CGSizeMake(NAN,50)};
    for (int i = 0; i < 3; ++i) {
        page.bounds = (CGRect){CGPointZero,cases[i]};
        CGImageRef image = kb_render_pdf_page_cgimage(page,72);
        bool ok = i == 2 ? !image : image && CGImageGetWidth(image)*CGImageGetHeight(image)<=12000000;
        printf("pixel cap case=%d accepted=%d pass=%d\n",i,image!=NULL,ok);
        if (!ok) ++errors;
        if(image) CGImageRelease(image);
    }
    page.bounds=CGRectMake(0,0,72,72); page.throws=YES;
    @try { kb_render_pdf_page_cgimage(page,72); ++errors; }
    @catch (NSException *ex) {
        long retains = CFGetRetainCount(page.retainedContext);
        printf("draw exception retained context owners=%ld expected=1\n", retains);
        if(retains != 1) ++errors;
        CGContextRelease(page.retainedContext);
    }
    return errors != 0;
}}
