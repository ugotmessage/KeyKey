#import <Foundation/Foundation.h>

// Match update/channels.py. A stable release follows all betas of the same base.
static inline NSArray *KKVersionParts(NSString *version)
{
    if (![version isKindOfClass:NSString.class] || version.length > 48) return nil;
    NSString *pattern = @"^(0|[1-9][0-9]{0,8})[.](0|[1-9][0-9]{0,8})[.](0|[1-9][0-9]{0,8})(-beta[1-9][0-9]{0,8})?\\z";
    if ([version rangeOfString:pattern options:NSRegularExpressionSearch].location == NSNotFound) return nil;
    NSArray *parts = [version componentsSeparatedByString:@"-beta"];
    NSArray *base = [parts[0] componentsSeparatedByString:@"."];
    return @[@([base[0] integerValue]), @([base[1] integerValue]), @([base[2] integerValue]),
             parts.count == 1 ? @(NSIntegerMax) : @([parts[1] integerValue])];
}

static inline BOOL KKNewer(NSString *version, NSString *current)
{
    NSArray *a = KKVersionParts(version), *b = KKVersionParts(current);
    if (!a || !b) return NO;
    for (NSUInteger i = 0; i < a.count; i++) {
        NSComparisonResult order = [a[i] compare:b[i]];
        if (order != NSOrderedSame) return order == NSOrderedDescending;
    }
    return NO;
}

static inline NSString *KKLatestRelease(NSArray *releases, BOOL beta)
{
    NSString *best = nil;
    for (NSDictionary *release in releases) {
        if (![release isKindOfClass:NSDictionary.class] ||
            ![release[@"draft"] isEqual:@NO] ||
            ![release[@"prerelease"] isKindOfClass:NSNumber.class]) continue;
        NSString *tag = release[@"tag_name"];
        if (![tag isKindOfClass:NSString.class] || ![tag hasPrefix:@"v"]) continue;
        NSString *version = [tag substringFromIndex:1];
        if (!KKVersionParts(version)) continue;
        BOOL testing = [version containsString:@"-beta"];
        if (testing != [release[@"prerelease"] boolValue] || (testing && !beta)) continue;
        if (!best || KKNewer(version, best)) best = version;
    }
    return best;
}
