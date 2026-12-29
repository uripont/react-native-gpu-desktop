// [macOS]
// Writes one line to standard output and flushes it, so the benchmark runner sees the
// "bench-ready" and "bench-paused" lines. Release builds may drop console.log.

#import <React/RCTBridgeModule.h>
#import <stdio.h>

@interface BenchLog : NSObject <RCTBridgeModule>
@end

@implementation BenchLog

RCT_EXPORT_MODULE()

RCT_EXPORT_METHOD(write:(NSString *)line)
{
  fputs([line UTF8String], stdout);
  fputc('\n', stdout);
  fflush(stdout);
}

@end
