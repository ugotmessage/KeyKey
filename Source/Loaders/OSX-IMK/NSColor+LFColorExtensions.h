// [AUTO_HEADER]

#import <Cocoa/Cocoa.h>


@interface NSColor(LFColorExtensions)
+ (NSAppearance *)cvCandidateAppearance;
+ (NSColor *)highlightGradientFromColor;
+ (NSColor *)highlightGradientToColor;
- (NSColor *)gradientToColor;

@end
