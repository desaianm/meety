#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

// All UI and Accessibility state belongs to the main queue.
typedef enum { Idle, Starting, Recording, Finishing } Phase;
static Phase phase;
static NSStatusItem *item;
static NSMenuItem *status, *copyItem, *cancelItem, *accessItem;
static NSString *pending;
static AXUIElementRef target;
static id monitor;
static NSTimer *holdTimer, *releaseWatch;
static const unsigned short rightOption = 61;
static void (*toggle)(bool start, bool cancel);

static id attribute(AXUIElementRef element, CFStringRef name) {
    CFTypeRef value = NULL;
    AXUIElementCopyAttributeValue(element, name, &value);
    return CFBridgingRelease(value);
}

static AXUIElementRef focused(void) {
    AXUIElementRef system = AXUIElementCreateSystemWide();
    CFTypeRef field = NULL;
    AXUIElementCopyAttributeValue(system, kAXFocusedUIElementAttribute, &field);
    CFRelease(system);
    if (!field) return NULL;
    NSString *role = attribute(field, kAXRoleAttribute);
    NSString *subrole = attribute(field, kAXSubroleAttribute);
    if ([subrole isEqual:@"AXSecureTextField"] ||
        ![@[@"AXTextField", @"AXTextArea", @"AXComboBox", @"AXSearchField"] containsObject:role ?: @""]) {
        CFRelease(field);
        return NULL;
    }
    return field;
}

static bool insert(NSString *text) {
    AXUIElementRef current = focused();
    if (!current) return false;
    bool same = target && CFEqual(current, target);
    CFRelease(current);
    if (!same) return false;
    // Address the original control directly. Never send a global paste.
    return AXUIElementSetAttributeValue(target, kAXSelectedTextAttribute,
                                       (__bridge CFStringRef)text) == kAXErrorSuccess;
}

static void show(NSString *title, NSString *detail) {
    item.button.title = title;
    item.button.toolTip = detail;
    status.title = detail;
    cancelItem.hidden = phase != Recording && phase != Starting;
}

static void finish(bool cancel) {
    [releaseWatch invalidate];
    phase = Finishing;
    show(@" …", cancel ? @"Cancelling…" : @"Transcribing locally…");
    toggle(false, cancel);
}

void listening(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (phase != Starting) return;
        phase = Recording;
        show(@" ● REC", @"Release right Option to finish · Esc to cancel");
    });
}

void processing(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        [releaseWatch invalidate];
        phase = Finishing;
        show(@" …", @"Transcribing locally…");
    });
}

void completed(const char *message, bool error) {
    @autoreleasepool {
        NSString *text = [NSString stringWithUTF8String:message];
        dispatch_async(dispatch_get_main_queue(), ^{
            [releaseWatch invalidate];
            phase = Idle;
            if (error) show(@" !", text);
            else if (text.length && !insert(text)) {
                pending = text;
                copyItem.hidden = NO;
                show(@" Copy", @"Couldn’t insert · Copy dictation from this menu");
            } else show(@"", @"Hold right Option to dictate");
            if (target) CFRelease(target);
            target = NULL;
        });
    }
}

static void beginHold(void) {
    if (phase != Idle || !monitor || !(NSEvent.modifierFlags & NSEventModifierFlagOption)) return;
    target = focused();
    if (!target) { show(@" !", @"Focus a supported, non-password text field"); return; }
    pending = nil;
    copyItem.hidden = YES;
    phase = Starting;
    show(@" …", @"Starting microphone…");
    toggle(true, false);
    // A menu or a focus switch can swallow the release event.
    releaseWatch = [NSTimer scheduledTimerWithTimeInterval:0.1 repeats:YES block:^(__unused NSTimer *timer) {
        if (!(NSEvent.modifierFlags & NSEventModifierFlagOption)) finish(false);
    }];
}

static void handle(NSEvent *event) {
    // A release, another key or a mouse click disarms the pending hold.
    [holdTimer invalidate];
    holdTimer = nil;
    bool option = event.type == NSEventTypeFlagsChanged && event.keyCode == rightOption;
    NSEventModifierFlags flags = event.modifierFlags &
        (NSEventModifierFlagOption | NSEventModifierFlagCommand |
         NSEventModifierFlagShift | NSEventModifierFlagControl | NSEventModifierFlagFunction);
    if (phase == Recording || phase == Starting) {
        // Only an unmodified right Option release commits the clip.
        finish(!(option && flags == 0));
    } else if (phase == Idle && option && flags == NSEventModifierFlagOption) {
        // Filter taps and ordinary shortcuts before opening the microphone.
        holdTimer = [NSTimer scheduledTimerWithTimeInterval:0.12 repeats:NO block:^(__unused NSTimer *timer) {
            beginHold();
        }];
    }
}

@interface DictationMenu : NSObject
@end
@implementation DictationMenu
- (void)cancel:(id)sender { if (phase == Starting || phase == Recording) finish(true); }
- (void)copyText:(id)sender {
    if (!pending) return;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    [board clearContents];
    if ([board setString:pending forType:NSPasteboardTypeString]) {
        pending = nil;
        copyItem.hidden = YES;
        show(@"", @"Copied · Press ⌘V to paste");
    }
}
- (void)permission:(id)sender {
    NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt:@YES};
    AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:
        @"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]];
}
- (void)checkAccess:(NSTimer *)timer {
    if (AXIsProcessTrusted()) {
        if (!monitor) {
            monitor = [NSEvent addGlobalMonitorForEventsMatchingMask:
                NSEventMaskFlagsChanged | NSEventMaskKeyDown | NSEventMaskLeftMouseDown |
                NSEventMaskRightMouseDown | NSEventMaskOtherMouseDown
                handler:^(NSEvent *event){ handle(event); }];
            accessItem.hidden = monitor != nil;
            if (monitor) show(@"", @"Hold right Option to dictate");
            else show(@" !", @"Restart Meety Dictate after granting access");
        }
    } else {
        if (monitor) {
            [holdTimer invalidate];
            [NSEvent removeMonitor:monitor];
            monitor = nil;
            if (phase == Recording || phase == Starting) finish(true);
        }
        accessItem.hidden = NO;
        show(@" !", @"Allow Accessibility to use right Option");
    }
}
@end

void run_menu(void (*callback)(bool, bool)) {
    @autoreleasepool {
        toggle = callback;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
        item.button.image = [NSImage imageWithSystemSymbolName:@"mic" accessibilityDescription:@"Meety Dictate"];
        item.button.imagePosition = NSImageLeft;
        NSMenu *menu = [NSMenu new];
        item.menu = menu;
        DictationMenu *controller = [DictationMenu new];
        status = [menu addItemWithTitle:@"Meety Dictate" action:nil keyEquivalent:@""];
        accessItem = [menu addItemWithTitle:@"Allow Accessibility…" action:@selector(permission:) keyEquivalent:@""];
        cancelItem = [menu addItemWithTitle:@"Cancel Dictation" action:@selector(cancel:) keyEquivalent:@""];
        copyItem = [menu addItemWithTitle:@"Copy Dictation" action:@selector(copyText:) keyEquivalent:@""];
        copyItem.hidden = YES;
        accessItem.target = cancelItem.target = copyItem.target = controller;
        [menu addItem:NSMenuItem.separatorItem];
        [menu addItemWithTitle:@"Quit Meety Dictate" action:@selector(terminate:) keyEquivalent:@"q"];
        [controller checkAccess:nil];
        [NSTimer scheduledTimerWithTimeInterval:3 target:controller selector:@selector(checkAccess:) userInfo:nil repeats:YES];
        [NSApp run];
    }
}
