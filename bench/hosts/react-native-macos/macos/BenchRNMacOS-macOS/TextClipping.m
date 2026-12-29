// [macOS]
// Makes every text view clip to its own bounds. Without it react-native-macos
// 0.83.2 draws all texts of a list again at each scroll step, also those out of
// sight, because AppKit takes a view that does not clip as one that may show
// anywhere: the stress app's scroll scene then runs at 4 frames per second, and
// at 40 with it. See docs/benchmarks.md.

#import <AppKit/AppKit.h>
#import <objc/message.h>
#import <objc/runtime.h>

@interface TextClipping : NSObject
@end

@implementation TextClipping

+ (void)load
{
  Class text = NSClassFromString(@"RCTParagraphTextView");
  NSAssert(text, @"react-native-macos has renamed its text view");
  SEL init = @selector(initWithFrame:);
  // RCTUIView has a `clipsToBounds` of its own, which AppKit does not see.
  void (*setClips)(id, SEL, BOOL) =
      (void (*)(id, SEL, BOOL))[NSView instanceMethodForSelector:@selector(setClipsToBounds:)];
  id (*original)(id, SEL, NSRect) = (id (*)(id, SEL, NSRect))[text instanceMethodForSelector:init];
  IMP clipped = imp_implementationWithBlock(^id(id view, NSRect frame) {
    view = original(view, init, frame);
    setClips(view, @selector(setClipsToBounds:), YES);
    return view;
  });
  Method method = class_getInstanceMethod(text, init);
  // Only this class changes, whether or not it has the method itself.
  class_replaceMethod(text, init, clipped, method_getTypeEncoding(method));
}

@end
