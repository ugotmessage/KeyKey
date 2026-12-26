// [AUTO_HEADER]

#import "CVFloatingTableView.h"
#import "NSColor+LFColorExtensions.h"
#import "CVCandidatePalette.h"

@implementation CVFloatingTableView

- (void)dealloc
{
	[_tableBackgroundColor release];	
	[super dealloc];
}
- (void)awakeFromNib
{
	_tableBackgroundColor = [[NSColor clearColor] retain];
}
- (NSFocusRingType)focusRingType
{
	return NSFocusRingTypeNone;
}
- (void)setTablebackgroundColor: (NSColor *)aColor
{
	NSColor *tmp;	
	tmp = _tableBackgroundColor;
	_tableBackgroundColor = [aColor retain];
	[tmp release];	
}
- (id)_highlightColorForCell:(NSCell *)cell
{
	return nil;
}
- (void)highlightSelectionInClipRect:(NSRect)clipRect
{
	[_tableBackgroundColor setFill];
	[[NSBezierPath bezierPathWithRect:clipRect] fill];
	
	int selectedRow = [self selectedRow];
	if (selectedRow == -1)
		return;

	CVPaintSelection([self rectOfRow:selectedRow], [NSColor highlightGradientFromColor]);
} 

@end
