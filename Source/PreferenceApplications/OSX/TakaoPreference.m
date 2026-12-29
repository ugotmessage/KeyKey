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

@interface ThemeButton : NSButton
@property(nonatomic, assign) TakaoGlobal *settings;
@end

@implementation ThemeButton
- (void)refresh:(NSNotification *)note { [self setNeedsDisplay:YES]; }
- (void)drawRect:(NSRect)rect
{
    NSColor *accent = [_settings previewColor];
    [accent setFill];
    [[NSBezierPath bezierPathWithRoundedRect:self.bounds xRadius:6 yRadius:6] fill];
    NSDictionary *attributes = @{NSForegroundColorAttributeName:CVSelectionInk(accent),
        NSFontAttributeName:[NSFont systemFontOfSize:13 weight:NSFontWeightSemibold]};
    [self.title drawAtPoint:NSMakePoint(7, floor((NSHeight(self.bounds) -
        [self.title sizeWithAttributes:attributes].height) / 2)) withAttributes:attributes];
}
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
	
	[window setAppearance:CVCandidateAppearance([_takaoGlobalController candidateAppearanceMode])];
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

- (void)selectAppearance:(NSPopUpButton *)sender
{
    NSString *mode = sender.selectedItem.representedObject;
    [_takaoGlobalController setCandidateAppearanceMode:mode];
    [window setAppearance:CVCandidateAppearance(mode)];
    [[window contentView] setNeedsDisplay:YES];
}

- (void)reviewSettings:(id)sender
{
    NSUserDefaults *prefs = [[[NSUserDefaults alloc] initWithSuiteName:@"io.github.ugotmessage.KeyKey.CorrectionReview"] autorelease];
    NSAlert *alert = [[[NSAlert alloc] init] autorelease];
    alert.messageText = @"FM 選字後分析（實驗功能）";
    alert.informativeText = @"手動改選後，僅在引擎信心低於門檻時，使用本機 Apple Intelligence 分析本次組字。分數依候選數與斷詞估算，並非機率。只累計類別，不儲存句子、不改字。原有個人學習獨立運作。";
    NSView *box = [[[NSView alloc] initWithFrame:NSMakeRect(0,0,320,188)] autorelease];
    NSButton *enabled = [NSButton checkboxWithTitle:@"啟用本機 FM 分析（需 macOS 26 以上）" target:nil action:nil];
    enabled.frame = NSMakeRect(0,162,320,22);
    enabled.state = [prefs boolForKey:@"enabled"] ? NSControlStateValueOn : NSControlStateValueOff;
    if (@available(macOS 26, *)) {} else { enabled.enabled = NO; }
    [box addSubview:enabled];
    NSPopUpButton *threshold = [[[NSPopUpButton alloc] initWithFrame:NSMakeRect(0,130,260,26) pullsDown:NO] autorelease];
    for (NSNumber *n in @[@30,@50,@70,@90,@100]) {
        [threshold addItemWithTitle:[NSString stringWithFormat:@"信心達 %@ 分時略過分析",n]];
        threshold.lastItem.tag = n.integerValue;
    }
    [threshold selectItemWithTag:([prefs integerForKey:@"threshold"] ?: 70)];
    [box addSubview:threshold];
    NSString *summary = [NSString stringWithFormat:@"前文 %ld　後文 %ld　雙側 %ld\n斷詞 %ld　未確定 %ld　無法分析 %ld",
        (long)[prefs integerForKey:@"preceding"],(long)[prefs integerForKey:@"following"],
        (long)[prefs integerForKey:@"both"],(long)[prefs integerForKey:@"boundary"],
        (long)[prefs integerForKey:@"uncertain"],(long)[prefs integerForKey:@"unavailable"]];
    NSTextField *stats = [NSTextField wrappingLabelWithString:summary];
    stats.frame = NSMakeRect(0,76,320,48);
    [box addSubview:stats];
    NSDictionary *tips = @{@"preceding":@"前文有助判斷。保留前面的詞一起選字。",
        @"following":@"後文有助判斷。多打幾個字後再回頭選字。",
        @"both":@"前後文都重要。保留完整詞組再選字。",
        @"boundary":@"斷詞有誤。請在錯誤詞組的起點選取正確長度的字詞。",
        @"uncertain":@"線索不足。可在相同語境重選，累積個人偏好。",
        @"unavailable":@"分析未完成。請確認 Apple Intelligence 與繁體中文支援。"};
    NSString *tip = tips[[prefs stringForKey:@"latest"] ?: @""] ?: @"尚無分析。手動改選後再打開此頁查看。";
    NSTextField *hint = [NSTextField wrappingLabelWithString:[@"最近一次分析： " stringByAppendingString:tip]];
    hint.frame = NSMakeRect(0,2,320,64);
    [box addSubview:hint];
    alert.accessoryView = box;
    [alert addButtonWithTitle:@"儲存"];
    [alert addButtonWithTitle:@"取消"];
    if ([alert runModal] == NSAlertFirstButtonReturn) {
        [prefs setInteger:threshold.selectedItem.tag forKey:@"threshold"];
        [prefs setBool:enabled.state == NSControlStateValueOn forKey:@"enabled"];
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
        BOOL active = [item.itemIdentifier isEqual:toolbar.selectedItemIdentifier];
        NSButton *button = [[[(active ? ThemeButton.class : NSButton.class) alloc]
            initWithFrame:NSMakeRect(9, y, 134, 31)] autorelease];
        button.title = [@"  " stringByAppendingString:item.label];
        button.target = self;
        button.action = @selector(selectSection:);
        button.identifier = item.itemIdentifier;
        button.bordered = NO;
        button.alignment = NSTextAlignmentLeft;
        if (active) {
            [(ThemeButton *)button setSettings:_takaoGlobalController];
            [[NSNotificationCenter defaultCenter] addObserver:button selector:@selector(refresh:)
                name:@"CandidateScaleChanged" object:_takaoGlobalController];
        }
        [rail addSubview:button];
        y -= 35;
    }
    if (!general) return;
    NSButton *review = [NSButton buttonWithTitle:@"FM 選字後分析…" target:self action:@selector(reviewSettings:)];
    review.frame = NSMakeRect(6,265,140,26);
    [rail addSubview:review];
    NSPopUpButton *appearance = [[[NSPopUpButton alloc] initWithFrame:NSMakeRect(9, 165, 134, 26)
        pullsDown:NO] autorelease];
    NSString *locale = NSBundle.mainBundle.preferredLocalizations.firstObject;
    NSArray *labels = @[@"Follow System", @"Light", @"Dark"];
    NSString *title = @"Appearance";
    if ([locale hasPrefix:@"zh"]) {
        BOOL simplified = [locale containsString:@"CN"] || [locale containsString:@"Hans"];
        labels = simplified ? @[@"跟随系统", @"浅色", @"深色"] : @[@"跟隨系統", @"淺色", @"深色"];
        title = simplified ? @"外观模式" : @"外觀模式";
    }
    NSArray *options = @[@"Menu bar mode", @"Mode pop-up"];
    if ([locale hasPrefix:@"zh"]) {
        options = ([locale containsString:@"CN"] || [locale containsString:@"Hans"])
            ? @[@"菜单栏中英状态", @"切换时浮动提示"] : @[@"選單列中英狀態", @"切換時浮動提示"];
    }
    for (NSUInteger i = 0; i < 2; ++i) {
        NSButton *option = [NSButton checkboxWithTitle:options[i] target:_takaoGlobalController
            action:@selector(toggleModeOption:)];
        option.identifier = i == 0 ? @"ShowModeStatus" : @"ShowModeHint";
        option.font = [NSFont systemFontOfSize:12];
        option.frame = NSMakeRect(12, 240 - 23 * i, 136, 21);
        option.state = [_takaoGlobalController modeOption:option.identifier] ? NSControlStateValueOn : NSControlStateValueOff;
        [rail addSubview:option];
    }
    NSTextField *label = [NSTextField labelWithString:title];
    label.frame = NSMakeRect(14, 193, 124, 17);
    label.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
    [rail addSubview:label];
    appearance.identifier = @"CandidateAppearance";
    appearance.accessibilityLabel = title;
    [appearance addItemsWithTitles:labels];
    NSString *mode = [_takaoGlobalController candidateAppearanceMode];
    NSArray *modes = @[@"system", @"light", @"dark"];
    for (NSUInteger i = 0; i < modes.count; ++i) {
        NSString *value = modes[i];
        NSMenuItem *item = [appearance itemAtIndex:i];
        item.representedObject = value;
        if ([value isEqual:mode]) [appearance selectItem:item];
    }
    appearance.target = self;
    appearance.action = @selector(selectAppearance:);
    [rail addSubview:appearance];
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
    CGFloat height = MAX(paneSize.height + 24, (view == _generalView ? 318 : 232) + [[[window toolbar] items] count] * 35);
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
