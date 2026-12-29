#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

#[path = "../../../shared/output.rs"] mod output;

use std::sync::atomic::{
   AtomicBool,
   Ordering,
};

use output::{
   Api,
   Object,
};

type Reply = unsafe extern "C" fn(slot: Object, bytes: *const u8, len: usize);

const LAST: bool = false;

static MONO: AtomicBool = AtomicBool::new(false);

fn active() -> bool {
   MONO.load(Ordering::Relaxed)
}

fn apply([left, right]: [f32; 2]) -> [f32; 2] {
   [f32::midpoint(left, right); 2]
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn sunbird_native_init(api: *const Api) -> i32 {
   let Some(api) = (unsafe { api.as_ref() }) else {
      return 1;
   };
   if let Err(reason) = output::install(api) {
      api.say(0, &reason);
      return 1;
   }
   0
}

#[unsafe(no_mangle)]
pub extern "C" fn sunbird_native_unload() {
   MONO.store(false, Ordering::Relaxed);
   output::remove();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mono_voices_set(arg: *const u8, len: usize, _reply: Reply, _slot: Object) {
   if len == 1 {
      MONO.store(unsafe { *arg } == 1, Ordering::Relaxed);
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn plays_both_sides_evenly() {
      assert_eq!(apply([0.5, 0.0]), [0.25, 0.25]);
      assert_eq!(apply([0.5, 0.5]), [0.5, 0.5]);
   }
}
