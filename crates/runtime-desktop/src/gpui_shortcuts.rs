//! Intercepts GPUI's translated key-down events for plugin shortcuts.

use std::{
   ffi::c_void,
   sync::OnceLock,
};

use phoenix_hook::image::Image;

use crate::shortcuts::{self, Modifiers};

type Dispatch = unsafe fn(*mut c_void, *mut u8, *mut c_void) -> (bool, bool);
type DropEvent = unsafe fn(*mut u8);

static ORIGINAL: OnceLock<Dispatch> = OnceLock::new();
static DROP_EVENT: OnceLock<DropEvent> = OnceLock::new();

pub fn install(image: &Image<'static>, ix: &crate::located::LazyIndex<'_>) {
   let (dispatch, drop_event) = match phoenix_sigs::locate::gpui::keystroke_dispatch(ix) {
      Ok(found) => found,
      Err(err) => {
         log::warn!("gpui shortcuts: {err}");
         return;
      },
   };
   // SAFETY: the locator checked the dispatcher and its matching event destructor.
   let _ = DROP_EVENT.set(unsafe { std::mem::transmute::<usize, DropEvent>(drop_event) });
   // SAFETY: installed before Discord runs, with its own dispatcher ABI.
   if let Some(original) = unsafe {
      crate::hook::<Dispatch>(image, dispatch, detour as *const () as usize, "GPUI shortcuts")
   } {
      let _ = ORIGINAL.set(original);
      log::info!("gpui shortcuts: installed translated dispatch");
   }
}

pub fn ready() -> bool {
   ORIGINAL.get().is_some()
}

/// Presses Discord's shortcut for `key` (one ASCII character) with Ctrl, or
/// Command on macOS, as if typed into `window`: what its keymap binds to it
/// runs. Returns whether GPUI took the key-down.
///
/// # Safety
///
/// `window` and `app` are the live `&mut Window` and `&mut App` of a GPUI
/// listener running on the UI thread.
pub unsafe fn press(window: *mut c_void, app: *mut c_void, key: &'static [u8; 1]) -> bool {
   /// Offsets of the key-down `PlatformInput` the detour reads: its tag,
   /// `keystroke.key` as `(cap, ptr, len)`, `keystroke.key_char`, the
   /// modifiers and `is_held`.
   const KEY: usize = 8;
   const KEY_CHAR: usize = 32;
   const CONTROL: usize = 56;
   const PLATFORM: usize = 59;
   /// `Option<String>::None`: a capacity past `isize::MAX`.
   const NONE: usize = 1 << 63;
   let Some(&original) = ORIGINAL.get() else {
      return false;
   };
   let mut event = [0u8; 0x100];
   let mut put = |at: usize, word: usize| {
      event[at..at + 8].copy_from_slice(&word.to_ne_bytes());
   };
   put(0, 7);
   // Capacity 0: dropping the event frees nothing of ours.
   put(KEY, 0);
   put(KEY + 8, key.as_ptr().addr());
   put(KEY + 16, 1);
   put(KEY_CHAR, NONE);
   event[if cfg!(target_os = "macos") { PLATFORM } else { CONTROL }] = 1;
   // SAFETY: a key-down laid out as the locator verified, which the
   // dispatcher takes and drops; the caller vouches for `window` and `app`.
   let (_, handled) = unsafe { original(window, event.as_mut_ptr(), app) };
   handled
}

#[cfg_attr(not(windows), expect(clippy::missing_const_for_fn, reason = "Windows checks the live keyboard state"))]
fn alt_gr() -> bool {
   #[cfg(windows)]
   {
      phoenix_ui_desktop::alt_gr_down()
   }
   #[cfg(not(windows))]
   false
}

unsafe fn detour(window: *mut c_void, event: *mut u8, app: *mut c_void) -> (bool, bool) {
   let original = *ORIGINAL.wait();
   // SAFETY: the locator validated the live PlatformInput tag and key-down fields.
   if !event.is_null() && unsafe { event.cast::<u32>().read_unaligned() } == 7 {
      // SAFETY: key-down owns the string and five modifier bytes at these offsets.
      let (ptr, len, control, alt, shift, platform, held) = unsafe {
         (
            event.add(16).cast::<*const u8>().read_unaligned(),
            event.add(24).cast::<usize>().read_unaligned(),
            event.add(56).read(),
            event.add(57).read(),
            event.add(58).read(),
            event.add(59).read(),
            event.add(64).read(),
         )
      };
      let (ctrl, extra_modifier) = if cfg!(target_os = "macos") {
         (platform == 1, control != 0)
      } else {
         (control == 1, platform != 0)
      };
      let bare = !ctrl && alt == 0 && shift == 0 && !extra_modifier;
      // SAFETY: the key string owns len live bytes until the event is dropped.
      if bare && len == 5 && !ptr.is_null() && unsafe { std::slice::from_raw_parts(ptr, len) } == b"enter"
         && crate::modal::submit_on_enter(app)
      {
         // SAFETY: this call takes ownership of the same input the original would drop.
         unsafe { (DROP_EVENT.wait())(event) };
         return (false, true);
      }
      if (ctrl || alt == 1) && !extra_modifier && !alt_gr()
         && (1..=32).contains(&len) && !ptr.is_null()
      {
         // SAFETY: the key string owns len live bytes until the event is dropped.
         let key = unsafe { std::slice::from_raw_parts(ptr, len) };
         if std::str::from_utf8(key).is_ok_and(|key| {
            shortcuts::take(key, Modifiers {
               ctrl,
               shift: shift == 1,
               alt: alt == 1,
            }, held != 0)
         }) {
            // SAFETY: this call takes ownership of the same input the original would drop.
            unsafe { (DROP_EVENT.wait())(event) };
            return (false, true);
         }
      }
   }
   // SAFETY: forwards the host's live window, owned event, and app unchanged.
   unsafe { original(window, event, app) }
}
