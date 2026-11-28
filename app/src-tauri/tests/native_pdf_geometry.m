// macOS native geometry regression. Compile with the same frameworks as native/macos_pdf_vision.m.
#import <AppKit/AppKit.h>
#include "../native/macos_pdf_vision.m"
int main(void) { @autoreleasepool {
    int failed=0;
    NSString *directory=[NSTemporaryDirectory() stringByAppendingPathComponent:[@"knowledge-pdf-geometry-" stringByAppendingString:NSUUID.UUID.UUIDString]];
    [[NSFileManager defaultManager]createDirectoryAtPath:directory withIntermediateDirectories:YES attributes:nil error:nil];
    for(int offset=0;offset<=50;offset+=50) {
        NSString *path=[directory stringByAppendingPathComponent:[NSString stringWithFormat:@"geometry-%d.pdf",offset]];
        CGRect media=CGRectMake(offset,offset,200,100);
        CGContextRef writer=CGPDFContextCreateWithURL((__bridge CFURLRef)[NSURL fileURLWithPath:path],&media,NULL);
        CGPDFContextBeginPage(writer,NULL);
        CGContextSetRGBFillColor(writer,0,0,0,1);CGContextFillRect(writer,media);
        CGContextSetRGBFillColor(writer,1,1,1,1);CGContextFillRect(writer,CGRectInset(media,8,8));
        CGContextSetRGBFillColor(writer,0,0,0,1);
        CGContextSelectFont(writer,"Helvetica",12,kCGEncodingMacRoman);
        CGContextSetTextDrawingMode(writer,kCGTextFill);
        CGContextShowTextAtPoint(writer,offset+20,offset+40,"GEOMETRY TEST",13);
        CGPDFContextEndPage(writer);CGPDFContextClose(writer);CGContextRelease(writer);
        PDFDocument *doc=[[PDFDocument alloc]initWithURL:[NSURL fileURLWithPath:path]];PDFPage *page=[doc pageAtIndex:0];
        for(int rotation=0;rotation<360;rotation+=90) {
            [page setRotation:rotation];CGRect layout=CGRectApplyAffineTransform([page boundsForBox:kPDFDisplayBoxMediaBox],[page transformForBox:kPDFDisplayBoxMediaBox]);
            CGImageRef image=kb_render_pdf_page_cgimage(page,72);
            if(!image){failed++;continue;}
            size_t w=CGImageGetWidth(image),h=CGImageGetHeight(image);bool dimensions=w==(size_t)round(layout.size.width)&&h==(size_t)round(layout.size.height);
            CFDataRef data=CGDataProviderCopyData(CGImageGetDataProvider(image));const UInt8 *p=CFDataGetBytePtr(data);size_t row=CGImageGetBytesPerRow(image);bool corners=true;
            for(int x=0;x<2;x++)for(int y=0;y<2;y++){size_t px=x?w-3:2,py=y?h-3:2;const UInt8 *v=p+py*row+px*4;if(v[0]>40||v[1]>40||v[2]>40)corners=false;}
            printf("PDF_GEOMETRY origin=%d rotation=%d dimensions=%zux%zu expected=%.0fx%.0f border=%s\n",offset,rotation,w,h,layout.size.width,layout.size.height,corners?"PASS":"FAIL");
            NSArray *lines=kb_native_lines(page);
            bool textBounds=lines.count>0;
            for(NSDictionary *line in lines){NSArray *r=line[@"rect"];if(r.count!=4 || [r[0]doubleValue]<0 || [r[1]doubleValue]<0 || [r[2]doubleValue]>1 || [r[3]doubleValue]>1)textBounds=false;}
            printf("PDF_NATIVE_TEXT origin=%d rotation=%d bounds=%s lines=%lu\n",offset,rotation,textBounds?"PASS":"FAIL",(unsigned long)lines.count);
            if(!dimensions||!corners||!textBounds)failed++;CFRelease(data);CGImageRelease(image);
        }
    }
    [[NSFileManager defaultManager]removeItemAtPath:directory error:nil];
    return failed?1:0;
}}
