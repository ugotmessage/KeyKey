#import <Cocoa/Cocoa.h>

static inline NSAppearance *CVCandidateAppearance(NSString *mode)
{
    if ([mode isEqual:@"light"]) return [NSAppearance appearanceNamed:NSAppearanceNameAqua];
    if ([mode isEqual:@"dark"]) return [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    return nil; // Inherit the current system appearance.
}

static inline NSArray *CVPaletteNames(void)
{
    return @[@"Teal", @"Indigo", @"Amber", @"Graphite"];
}

static inline BOOL CVDarkAppearance(NSAppearance *appearance)
{
    return [[appearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua,
        NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
}

static inline NSColor *CVAccent(NSString *name)
{
    static const unsigned colors[][2] = {
        {0x10746e, 0x5eead4}, {0x2855c5, 0x8ab4ff},
        {0xa84c00, 0xffb454}, {0x303034, 0xe6e6ea}
    };
    NSUInteger index = [CVPaletteNames() indexOfObject:name ?: @"Teal"];
    if (index == NSNotFound) index = 0;
    unsigned rgb = colors[index][CVDarkAppearance([NSAppearance currentDrawingAppearance])];
    return [NSColor colorWithSRGBRed:(rgb >> 16) / 255.0 green:((rgb >> 8) & 255) / 255.0
        blue:(rgb & 255) / 255.0 alpha:1];
}

static inline NSColor *CVSelectionInk(NSColor *color)
{
    NSColor *rgb = [color colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
    CGFloat brightness = 0.299 * rgb.redComponent + 0.587 * rgb.greenComponent + 0.114 * rgb.blueComponent;
    return brightness > 0.55 ? NSColor.blackColor : NSColor.whiteColor;
}

static inline NSColor *CVSurface(void)
{
    return [NSColor colorWithName:nil dynamicProvider:^NSColor *(NSAppearance *appearance) {
        return [NSColor colorWithWhite:CVDarkAppearance(appearance) ? 0.13 : 0.985 alpha:1];
    }];
}

static inline void CVPaintSelection(NSRect rect, NSColor *color)
{
    [color setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSInsetRect(rect, 2, 1) xRadius:5 yRadius:5] fill];
}
