#pragma once
#import <Cocoa/Cocoa.h>

// Only the active IMK client owns the process-wide indicator. No key monitor,
// polling, input-source selection or focus change is needed.
static NSStatusItem *modeItem;
static NSPanel *modeHint;
static NSUInteger hintGeneration;

static void HideModeHint()
{
    ++hintGeneration;
    [modeHint orderOut:nil];
}

static void UpdateModeItem(NSString *title)
{
    if (!title) {
        if (modeItem) {
            [[NSStatusBar systemStatusBar] removeStatusItem:modeItem];
            [modeItem release];
            modeItem = nil;
        }
        return;
    }
    if (!modeItem)
        modeItem = [[[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength] retain];
    modeItem.button.title = title;
    NSString *detail = title;
    if ([title isEqual:@"⇪a"]) detail = @"暫時英文 · Caps Lock 關閉後回到中文";
    if ([title isEqual:@"⇪A"]) detail = @"英文 · Caps Lock 開啟";
    modeItem.button.toolTip = [@"好好打注音 · " stringByAppendingString:detail];
    modeItem.button.accessibilityLabel = modeItem.button.toolTip;
}

static void PresentMode(NSString *title, NSString *hint, id client)
{
    UpdateModeItem(title);
    HideModeHint();
    if (!hint) return;
    NSUInteger generation = hintGeneration;
    NSRect caret = NSZeroRect;
    @try {
        [client attributesForCharacterIndex:0 lineHeightRectangle:&caret];
    } @catch (NSException *exception) {
        caret = NSZeroRect;
    }
    // The client callback may have switched focus.
    if (generation != hintGeneration) return;
    NSRect screen = NSScreen.mainScreen.visibleFrame;
    BOOL located = NO;
    for (NSScreen *candidate in NSScreen.screens) {
        if (caret.size.height > 0 && NSPointInRect(caret.origin, candidate.visibleFrame)) {
            screen = candidate.visibleFrame;
            located = YES;
            break;
        }
    }
    if (!modeHint) {
        modeHint = [[NSPanel alloc] initWithContentRect:NSMakeRect(0, 0, 54, 36)
            styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
            backing:NSBackingStoreBuffered defer:NO];
        modeHint.opaque = NO;
        modeHint.backgroundColor = NSColor.clearColor;
        modeHint.ignoresMouseEvents = YES;
        modeHint.level = NSPopUpMenuWindowLevel;
        modeHint.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace |
            NSWindowCollectionBehaviorFullScreenAuxiliary | NSWindowCollectionBehaviorTransient;
        NSVisualEffectView *surface = [[[NSVisualEffectView alloc] initWithFrame:modeHint.contentView.bounds] autorelease];
        surface.material = NSVisualEffectMaterialHUDWindow;
        surface.state = NSVisualEffectStateActive;
        surface.wantsLayer = YES;
        surface.layer.cornerRadius = 9;
        surface.layer.masksToBounds = YES;
        modeHint.contentView = surface;
        NSTextField *label = [NSTextField labelWithString:@""];
        label.frame = NSMakeRect(0, 5, 54, 26);
        label.font = [NSFont systemFontOfSize:20 weight:NSFontWeightSemibold];
        label.alignment = NSTextAlignmentCenter;
        label.tag = 17;
        [surface addSubview:label];
    }
    NSTextField *label = (NSTextField *)[modeHint.contentView viewWithTag:17];
    label.stringValue = hint;
    CGFloat x = located ? NSMinX(caret) : NSMidX(screen) - 27;
    CGFloat y = located ? NSMinY(caret) - 42 : NSMaxY(screen) - 58;
    if (y < NSMinY(screen)) y = NSMaxY(caret) + 6;
    [modeHint setFrameOrigin:NSMakePoint(MAX(NSMinX(screen), MIN(x, NSMaxX(screen) - 54)),
        MAX(NSMinY(screen), MIN(y, NSMaxY(screen) - 36)))];
    [modeHint orderFrontRegardless];
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 600 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
        if (generation == hintGeneration) HideModeHint();
    });
}
