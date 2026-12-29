//! "Check for Updates…" under About in the menu with the app's name. The kit
//! that draws the window only puts its own fixed items there, so this one goes
//! in when you open the menu bar, and again whenever that menu was built anew.

#[cfg(not(target_os = "macos"))]
pub fn listen(_chosen: impl Fn() + 'static) {}

#[cfg(target_os = "macos")]
pub fn listen(chosen: impl Fn() + 'static) { mac::listen(Box::new(chosen)) }

#[cfg(all(target_os = "macos", any(debug_assertions, feature = "drive")))]
pub use mac::read;

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject, Sel};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::NSString;

    /// Ours, to know it again.
    const MARK: isize = 0x4b41;

    type Then = Box<dyn Fn()>;
    thread_local!(static HELD: RefCell<Option<(Retained<Keeper>, Then)>> = const { RefCell::new(None) });

    define_class!(
        // SAFETY: NSObject asks nothing of what is built on it, and this has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "KontinueMenuBar"]
        struct Keeper;

        impl Keeper {
            #[unsafe(method(opening:))]
            fn opening(&self, _note: &AnyObject) { put(self); }

            #[unsafe(method(look:))]
            fn look(&self, _item: Option<&AnyObject>) { HELD.with_borrow(|held| if let Some((_, then)) = held { then() }) }
        }
    );

    /// None when it is there already, or there is no menu yet.
    fn put(keeper: &Keeper) -> Option<()> {
        let (app, item) = (AnyClass::get(c"NSApplication")?, AnyClass::get(c"NSMenuItem")?);
        // SAFETY: every selector is AppKit's own with the arguments it takes, on
        // the main thread. The item doesn't keep its target; HELD does, for good.
        unsafe {
            let app: Retained<AnyObject> = msg_send![app, sharedApplication];
            let bar: Option<Retained<AnyObject>> = msg_send![&*app, mainMenu];
            let bar = bar?;
            let count: isize = msg_send![&*bar, numberOfItems];
            if count == 0 { return None }
            let first: Option<Retained<AnyObject>> = msg_send![&*bar, itemAtIndex: 0isize];
            let menu: Option<Retained<AnyObject>> = msg_send![&*first?, submenu];
            let menu = menu?;
            let there: Option<Retained<AnyObject>> = msg_send![&*menu, itemWithTag: MARK];
            if there.is_some() { return None }
            let (title, none) = (NSString::from_str("Check for Updates…"), NSString::from_str(""));
            let action: Sel = sel!(look:);
            let empty: objc2::rc::Allocated<AnyObject> = msg_send![item, alloc];
            let made: Retained<AnyObject> = msg_send![empty, initWithTitle: &*title, action: action, keyEquivalent: &*none];
            let () = msg_send![&*made, setTarget: keeper];
            let () = msg_send![&*made, setTag: MARK];
            let lines: isize = msg_send![&*menu, numberOfItems];
            let () = msg_send![&*menu, insertItem: &*made, atIndex: lines.min(1)];
        }
        Some(())
    }

    /// What is in the menu once it opens. With a number, that one is picked.
    #[cfg(any(debug_assertions, feature = "drive"))]
    pub fn read(pick: Option<isize>) -> Option<Vec<String>> {
        HELD.with_borrow(|held| held.as_ref().map(|(keeper, _)| keeper.clone())).map(|keeper| put(&keeper));
        // SAFETY: only AppKit's own selectors, on the main thread.
        unsafe {
            let app: Retained<AnyObject> = msg_send![AnyClass::get(c"NSApplication")?, sharedApplication];
            let bar: Option<Retained<AnyObject>> = msg_send![&*app, mainMenu];
            let first: Option<Retained<AnyObject>> = msg_send![&*bar?, itemAtIndex: 0isize];
            let menu: Option<Retained<AnyObject>> = msg_send![&*first?, submenu];
            let menu = menu?;
            let lines: isize = msg_send![&*menu, numberOfItems];
            let titles = (0..lines).map(|at| { let one: Retained<AnyObject> = msg_send![&*menu, itemAtIndex: at]; let title: Retained<NSString> = msg_send![&*one, title]; title.to_string() }).collect();
            if let Some(at) = pick { let () = msg_send![&*menu, performActionForItemAtIndex: at]; }
            Some(titles)
        }
    }

    pub fn listen(then: Then) {
        let (Some(main), Some(class)) = (MainThreadMarker::new(), AnyClass::get(c"NSNotificationCenter")) else { return };
        let empty = Keeper::alloc(main).set_ivars(());
        let name = NSString::from_str("NSMenuDidBeginTrackingNotification");
        // SAFETY: NSObject's own init, then a method that takes what is given here.
        let keeper: Retained<Keeper> = unsafe { msg_send![super(empty), init] };
        unsafe {
            let center: Retained<AnyObject> = msg_send![class, defaultCenter];
            let nothing: Option<&AnyObject> = None;
            let () = msg_send![&*center, addObserver: &*keeper, selector: sel!(opening:), name: &*name, object: nothing];
        }
        HELD.set(Some((keeper, then)));
    }
}
