/*
Copyright (c) 2012, Yahoo! Inc.  All rights reserved.
Copyrights licensed under the New BSD License. See the accompanying LICENSE
file for terms.
*/
// [AUTO_HEADER]

#import "TakaoPreference.h"
#import "TakaoWindow.h"
#import "TakaoGeneric.h"
#import "TakaoGlobal.h"
#import "TakaoAbout.h"

#import "../../Loaders/OSX-IMK/CVCandidatePalette.h"

@interface TakaoGlobal (CandidatePreview)
- (CGFloat)previewScale;
- (NSColor *)previewColor;
@end

@interface CandidatePreview : NSView
@property(nonatomic, assign) TakaoGlobal *settings;
@end

@implementation CandidatePreview
- (BOOL)isFlipped { return YES; }
- (void)refresh:(NSNotification *)note { [self setNeedsDisplay:YES]; }
- (void)drawRect:(NSRect)dirty
{
    [CVSurface() setFill];
    [[NSBezierPath bezierPathWithRoundedRect:self.bounds xRadius:9 yRadius:9] fill];
    CGFloat size = MIN(28, 16 * [_settings previewScale]);
    NSArray *words = @[@"變", @"善", @"革", @"為"];
    for (NSUInteger i = 0; i < words.count; i++) {
        NSRect row = NSMakeRect(3, 4 + i * 34, NSWidth(self.bounds) - 6, 34);
        if (i == 1) CVPaintSelection(row, [_settings previewColor]);
        NSColor *ink = i == 1 ? CVSelectionInk([_settings previewColor]) : NSColor.labelColor;
        [[NSString stringWithFormat:@"%lu", (unsigned long)i + 1] drawAtPoint:NSMakePoint(14, row.origin.y + 10)
            withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:11],
                NSForegroundColorAttributeName:i == 1 ? ink : NSColor.secondaryLabelColor}];
        [words[i] drawAtPoint:NSMakePoint(36, NSMidY(row) - size * .62)
            withAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:size], NSForegroundColorAttributeName:ink}];
    }
}
@end

@implementation TakaoPreference

- (void)dealloc
{
    [_aboutController release];
    [_defaultApplicationImage release];
    [super dealloc];
}

- (void)awakeFromNib
{
	[NSApp setDelegate:self];
	
	_defaultApplicationImage = [[NSApp applicationIconImage] copy];

	NSArray *fetchedModules = nil;
	NSMutableArray *genericModules = [NSMutableArray array];
	NSArray *loadedModules = nil;
	
	id ovService;
	@try {
		ovService = [NSConnection rootProxyForConnectionWithRegisteredName:OPENVANILLA_DO_CONNECTION_NAME host:nil];	
		if (ovService) {
			[ovService setProtocolForProxy:@protocol(OpenVanillaService)];
			fetchedModules = [ovService identifiersAndLocalizedNamesWithPattern:@"Generic-*"];

			NSEnumerator *moduleEnumerator = [fetchedModules objectEnumerator];
			NSArray *itemArray = nil;
			while (itemArray = [moduleEnumerator nextObject]) {
				NSString *name = [itemArray objectAtIndex:0];
				if (![name isEqualToString:@"Generic-cj-cin"] && ![name isEqualToString:@"Generic-simplex-cin"])
					[genericModules addObject:itemArray];
			}
			
			NSArray *info = [ovService dynamicallyLoadedModulePackageInfo];
			loadedModules = [NSArray arrayWithArray:info];
		}
		
		if ([genericModules count]) {
			_hasGenericInputMethods = YES;
			[_takaoGenericController setModules:genericModules];
		}
		
		if ([loadedModules count]) {
			_hasLoadedModules = YES;
			[_takaoLoadedModuleController setModules:loadedModules];
		}
	}
	@catch(NSException *e) {
		// NSLog(@"Exceptions raise on retreiving version info");
		// return;
	}
	
    // NIB awake order is unspecified. Build the complete general pane before
    // measuring it, even when the optional IMK service is absent or throws.
    [_takaoGlobalController setInputMethods:genericModules];

    _aboutController = [[TakaoAbout alloc] initWithModuleInfo:loadedModules];
	id toolbar = [[[NSToolbar alloc] initWithIdentifier:@"preferences toolbar"] autorelease];
    [toolbar setAllowsUserCustomization:NO];
    [toolbar setAutosavesConfiguration:NO];
	[toolbar setSizeMode:NSToolbarSizeModeSmall];
	[toolbar setDisplayMode:NSToolbarDisplayModeIconAndLabel];
	[toolbar setDelegate:self];
	[toolbar setSelectedItemIdentifier:GeneralToolbarItemIdentifier];
#if (MAC_OS_X_VERSION_MAX_ALLOWED < MAC_OS_X_VERSION_10_5)
    // cancel unified look and feel?
	int newHeight = [_generalView frame].size.height - [_keyboardLayoutContentView frame].size.height + 10;
	[_generalView setFrame:NSMakeRect(0, 0, 480, newHeight)];
	[_keyboardLayoutContentView removeFromSuperview];
#else
	[_keyboardLayoutContentView addSubview:_keyboardLayoutView];	
#endif
	
	[window setLevel:NSFloatingWindowLevel];
	[window setToolbar:toolbar];
	[window setToolbarStyle:NSWindowToolbarStylePreference];
    [toolbar setVisible:NO];
    [window setShowsToolbarButton:NO];
	[window center];
	[window setDelegate:self];
		
	[self setActiveView:_generalView animate:NO];
	[self setAppIcon:[NSImage imageNamed:@"general"]];	
	
	[window setTitle:LFLSTR(GeneralToolbarItemIdentifier)];
}

- (void)selectSection:(NSButton *)sender
{
    NSToolbar *toolbar = [window toolbar];
    for (NSToolbarItem *item in toolbar.items) {
        if ([item.itemIdentifier isEqual:sender.identifier]) {
            toolbar.selectedItemIdentifier = item.itemIdentifier;
            [self toggleActivePreferenceView:item];
            return;
        }
    }
}

- (void)addSidebar:(NSView *)container height:(CGFloat)height general:(BOOL)general
{
    NSVisualEffectView *rail = [[[NSVisualEffectView alloc] initWithFrame:NSMakeRect(0, 0, 152, height)] autorelease];
    rail.material = NSVisualEffectMaterialSidebar;
    rail.blendingMode = NSVisualEffectBlendingModeBehindWindow;
    [container addSubview:rail];
    NSToolbar *toolbar = [window toolbar];
    CGFloat y = height - 46;
    for (NSToolbarItem *item in toolbar.items) {
        NSButton *button = [NSButton buttonWithTitle:item.label target:self action:@selector(selectSection:)];
        button.frame = NSMakeRect(9, y, 134, 31);
        button.identifier = item.itemIdentifier;
        button.bordered = NO;
        button.alignment = NSTextAlignmentLeft;
        BOOL active = [item.itemIdentifier isEqual:toolbar.selectedItemIdentifier];
        if (active) {
            NSBox *pill = [[[NSBox alloc] initWithFrame:button.frame] autorelease];
            pill.boxType = NSBoxCustom;
            pill.borderWidth = 0;
            pill.cornerRadius = 6;
            pill.fillColor = [NSColor colorWithName:nil dynamicProvider:^NSColor *(NSAppearance *appearance) {
                return CVAccent(@"Teal");
            }];
            [rail addSubview:pill];
        }
        button.attributedTitle = [[[NSAttributedString alloc] initWithString:
            [@"  " stringByAppendingString:item.label] attributes:@{
                NSForegroundColorAttributeName:active ? [NSColor colorWithName:nil dynamicProvider:^NSColor *(NSAppearance *a) { return CVDarkAppearance(a) ? NSColor.blackColor : NSColor.whiteColor; }] : NSColor.labelColor,
                NSFontAttributeName:[NSFont systemFontOfSize:13 weight:active ? NSFontWeightSemibold : NSFontWeightRegular]}] autorelease];
        [rail addSubview:button];
        y -= 35;
    }
    if (!general) return;
    CandidatePreview *preview = [[[CandidatePreview alloc] initWithFrame:NSMakeRect(13, 14, 126, 144)] autorelease];
    preview.settings = _takaoGlobalController;
    [[NSNotificationCenter defaultCenter] addObserver:preview selector:@selector(refresh:) name:@"CandidateScaleChanged" object:_takaoGlobalController];
    [rail addSubview:preview];
}

- (void)setActiveView:(NSView *)view animate:(BOOL)flag
{
	NSEvent *e = [NSApp currentEvent];
	if ([e modifierFlags] & NSShiftKeyMask) {
		[window useSlowMotion];
	} else {
		[window stopSlowMotion];
	}
	
    if (!view) return;
    NSSize paneSize = [view frame].size;
    CGFloat height = MAX(paneSize.height + 24, 232 + [[[window toolbar] items] count] * 35);
    NSRect oldWindowFrame = [window frame];
    // AppKit includes this window's actual titlebar and toolbar metrics.
    // A fixed chrome height clips the bottom rows on newer macOS versions.
    NSRect windowFrame = [window frameRectForContentRect:
        NSMakeRect(0.0, 0.0, paneSize.width + 180, height)];
    windowFrame.origin.x = oldWindowFrame.origin.x;
    windowFrame.origin.y = NSMaxY(oldWindowFrame) - NSHeight(windowFrame);

    NSView *contentView = [window contentView];
    for (NSView *currentView in [[[contentView subviews] copy] autorelease]) {
        if (currentView != view) [currentView removeFromSuperview];
    }
    // Keep each pane's measured size while AppKit resizes its content view.
    // In particular, never override the content view frame behind NSWindow.
    BOOL autoresizes = [contentView autoresizesSubviews];
    [contentView setAutoresizesSubviews:NO];
    [window setFrame:windowFrame display:YES animate:flag];
    [self addSidebar:contentView height:height general:view == _generalView];
    [view setFrame:NSMakeRect(166, height - paneSize.height - 12, paneSize.width, paneSize.height)];
    if ([view superview] != contentView) [contentView addSubview:view];
    [contentView setAutoresizesSubviews:autoresizes];
}

- (void)setAppIcon:(NSImage *)image
{
	NSImage *i = [[[NSImage alloc] initWithSize:NSMakeSize(512.0, 512.0)] autorelease];
	int height = [i size].height;
	int width = [i size].width;	
	NSRect fullRect = NSMakeRect(0, 0, width, height);				 
	NSRect newRect = NSMakeRect(width/2, 0, width/2, height/2);
	[i lockFocus];
	[_defaultApplicationImage drawInRect:fullRect fromRect:NSZeroRect operation:NSCompositeSourceOver fraction:1.0];
	[image drawInRect:newRect fromRect:NSZeroRect operation:NSCompositeSourceOver fraction:1.0];
	[i unlockFocus];
	[window setMiniwindowImage:i];
}

- (void)toggleActivePreferenceView:(id)sender
{
	NSView *view = nil;
	
	if ([[sender itemIdentifier] isEqualToString:GeneralToolbarItemIdentifier])
		view = _generalView;
	else if ([[sender itemIdentifier] isEqualToString:PhoneticToolbarItemIdentifier])
		view = _phoneticView;
	else if ([[sender itemIdentifier] isEqualToString:CangjieToolbarItemIdentifier])
		view = _cangjieView;
	else if ([[sender itemIdentifier] isEqualToString:SimplexToolbarItemIdentifier])
		view = _simpexView;
	else if ([[sender itemIdentifier] isEqualToString:PhraseToolbarItemIdentifier])
		view = _phraseView;
	else if ([[sender itemIdentifier] isEqualToString:GenericToolbarItemIdentifier])
		view = _genericSettingView;	
	else if ([[sender itemIdentifier] isEqualToString:PluginToolbarItemIdentifier])
		view = _pluginView;
	else if ([[sender itemIdentifier] isEqualToString:UpdateToolbarItemIdentifier])
		view = _updateView;
    else if ([[sender itemIdentifier] isEqualToString:AboutToolbarItemIdentifier]) {
        view = [_aboutController view];
        [_aboutController refresh];
    }

    if (!view) return;
	
	if (view != _generalView) {
		[[NSColorPanel sharedColorPanel] orderOut:self];
	}
	
	[self setActiveView:view animate:YES];
	[self setAppIcon:[sender image]];	
	[window setTitle:LFLSTR([sender itemIdentifier])];
}

- (IBAction)showAbout:(id)sender
{
    NSToolbar *toolbar = [window toolbar];
    for (NSToolbarItem *item in [toolbar items]) {
        if ([item.itemIdentifier isEqualToString:AboutToolbarItemIdentifier]) {
            [toolbar setSelectedItemIdentifier:AboutToolbarItemIdentifier];
            [self toggleActivePreferenceView:item];
            [window makeKeyAndOrderFront:sender];
            break;
        }
    }
}

#pragma mark NSWindow delegate methods

- (void)windowWillClose:(NSNotification *)notification
{
	[[NSApplication sharedApplication] terminate:self];
}

@end
