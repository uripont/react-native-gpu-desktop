//! Links on macOS: the bundle's Info.plist names the schemes, and the system
//! sends the running app, or the one it starts, an Apple event with the link.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{class, define_class, msg_send, sel, AllocAnyThread, DefinedClass};

/// The class and the id of the event ('GURL', kAEGetURL).
const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
/// Its parameter with the link ('----', keyDirectObject).
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

struct Receiver {
    deliver: Box<dyn Fn(String)>,
}

define_class!(
    // SAFETY: NSObject has no requirements on its subclasses, and this one
    // does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "RNGPULinkReceiver"]
    #[ivars = Receiver]
    struct LinkReceiver;

    impl LinkReceiver {
        #[unsafe(method(receive:reply:))]
        fn receive(&self, event: &AnyObject, _reply: &AnyObject) {
            // SAFETY: the documented selectors of NSAppleEventDescriptor and
            // NSString; either object may be missing, and the bytes are
            // copied before the string is released.
            let link = unsafe {
                let link: *mut AnyObject =
                    msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT];
                let text: *mut AnyObject = msg_send![link, stringValue];
                if text.is_null() {
                    return;
                }
                let bytes: *const std::ffi::c_char = msg_send![text, UTF8String];
                std::ffi::CStr::from_ptr(bytes).to_string_lossy().into_owned()
            };
            (self.ivars().deliver)(link);
        }
    }
);

/// Called on the main thread before the event loop runs, so that the link
/// the app was started with arrives before the runtime starts.
pub(super) fn receive(deliver: impl Fn(String) + 'static) {
    let receiver = LinkReceiver::alloc().set_ivars(Receiver {
        deliver: Box::new(deliver),
    });
    // SAFETY: NSObject's initializer, and the documented selector of
    // NSAppleEventManager with a method of the signature it asks for.
    unsafe {
        let receiver: Retained<LinkReceiver> = msg_send![super(receiver), init];
        let manager: *mut AnyObject =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let () = msg_send![
            manager,
            setEventHandler: &*receiver,
            andSelector: sel!(receive:reply:),
            forEventClass: GET_URL,
            andEventID: GET_URL
        ];
        // The manager does not keep its handlers alive.
        std::mem::forget(receiver);
    }
}
