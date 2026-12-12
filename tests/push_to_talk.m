// Local handler test. No keyboard events are posted and no microphone is opened.
#import "../src/dictation/mac.m"
#include <assert.h>

static int commits, cancels;
static void observe(bool start, bool cancel) {
    assert(!start);
    if (cancel) cancels++; else commits++;
}

static void key(NSEventType type, unsigned short code, NSEventModifierFlags flags) {
    handle([NSEvent keyEventWithType:type location:NSZeroPoint modifierFlags:flags
        timestamp:1 windowNumber:0 context:nil characters:@"" charactersIgnoringModifiers:@""
        isARepeat:NO keyCode:code]);
}

int main(void) {
    @autoreleasepool {
        toggle = observe;
        key(NSEventTypeFlagsChanged, 58, NSEventModifierFlagOption);
        assert(!holdTimer);
        key(NSEventTypeFlagsChanged, 61, NSEventModifierFlagOption);
        assert(holdTimer.valid);
        key(NSEventTypeFlagsChanged, 61, 0);
        assert(!holdTimer && phase == Idle);
        key(NSEventTypeFlagsChanged, 61, NSEventModifierFlagOption);
        key(NSEventTypeKeyDown, 0, NSEventModifierFlagOption);
        assert(!holdTimer && !commits && !cancels);
        phase = Recording;
        key(NSEventTypeFlagsChanged, 61, 0);
        assert(phase == Finishing && commits == 1);
        key(NSEventTypeFlagsChanged, 61, 0);
        assert(commits == 1);
        phase = Starting;
        key(NSEventTypeFlagsChanged, 61, 0);
        assert(commits == 2);
        phase = Recording;
        key(NSEventTypeKeyDown, 53, NSEventModifierFlagOption);
        assert(cancels == 1 && commits == 2);
    }
}
