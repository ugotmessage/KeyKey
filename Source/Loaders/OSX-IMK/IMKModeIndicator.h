#pragma once
#import <Cocoa/Cocoa.h>

// Track the persistent mode separately from the hardware Caps Lock override.
// A held Shift is a chord, never a mode change on its own.
struct IMKModeIndicator {
    bool caps = false;
    bool ignoreCaps = false;
    bool showStatus = true;
    bool showHint = true;

    template<class Config> void configure(Config& settings) {
        ignoreCaps = settings.stringValueForKey("IgnoreCapsLockInChinese") == "true";
        showStatus = settings.stringValueForKey("ShowModeStatus") != "false";
        showHint = settings.stringValueForKey("ShowModeHint") != "false";
    }

    NSString *label(bool english) const {
        if (caps && english) return @"⇪A";
        if (caps && !ignoreCaps) return @"⇪a";
        return english ? @"英" : @"中";
    }
};
