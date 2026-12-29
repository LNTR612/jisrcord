//! The sound of a call on its way to `PipeWire`. Sunbird allows one hook on a
//! function, so the libraries built with this file share one: whichever holds
//! it runs the others' filters, and another takes it over when that one
//! unloads.

use std::{
   ffi::{
      CStr,
      CString,
      c_char,
      c_int,
      c_void,
   },
   os::unix::ffi::OsStringExt,
   ptr,
   sync::{
      OnceLock,
      atomic::{
         AtomicBool,
         AtomicPtr,
         Ordering,
      },
   },
   thread,
   time::Duration,
};

const ABI_VERSION: u32 = 1;
const RTLD_NOW: c_int = 2;
const RTLD_NOLOAD: c_int = 4;
const VOICE_STREAM: &CStr = c"discord-playback";
/// Where the others are: Jisr's libraries, and its pages, which have the volume booster in them.
const PLACES: [&[u8]; 2] = [b"/native/", b"/libjisr-pages.so"];
const TRIES: u32 = 10;
const PAUSE: Duration = Duration::from_millis(100);

const GONE: i32 = 0;
const LIVE: i32 = 1;
const HOLDS: i32 = 2;

pub type Object = *mut c_void;
type QueueBuffer = unsafe extern "C" fn(stream: Object, buffer: *mut StreamBuffer) -> c_int;
type StreamProperties = unsafe extern "C" fn(stream: Object) -> *const c_void;
type GetProperty = unsafe extern "C" fn(*const c_void, *const c_char) -> *const c_char;
type Filter = unsafe extern "C" fn(stream: Object, buffer: *mut StreamBuffer);
type State = unsafe extern "C" fn() -> i32;
type Changed = unsafe extern "C" fn();

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Api {
   pub version: u32,
   pub context: usize,
   pub log:     unsafe extern "C" fn(context: usize, level: u32, text: *const u8, len: usize),
   pub hook: unsafe extern "C" fn(
      context: usize,
      target: Object,
      detour: Object,
      original: *mut Object,
   ) -> i32,
}

impl Api {
   pub fn say(&self, level: u32, text: &str) {
      unsafe { (self.log)(self.context, level, text.as_ptr(), text.len()) };
   }
}

#[repr(C)]
pub struct StreamBuffer {
   buffer: *mut Buffer,
}

#[repr(C)]
struct Buffer {
   n_metas: u32,
   n_datas: u32,
   metas:   Object,
   datas:   *mut Data,
}

#[repr(C)]
struct Data {
   kind:       u32,
   flags:      u32,
   fd:         i64,
   map_offset: u32,
   max_size:   u32,
   data:       *mut u8,
   chunk:      *mut Chunk,
}

#[repr(C)]
struct Chunk {
   offset: u32,
   size:   u32,
   stride: i32,
   flags:  i32,
}

#[repr(C)]
struct Loaded {
   base: usize,
   name: *const c_char,
}

#[repr(C)]
struct Owner {
   file:   *const c_char,
   base:   Object,
   symbol: *const c_char,
   at:     Object,
}

unsafe extern "C" {
   fn dlopen(name: *const c_char, flags: c_int) -> Object;
   fn dlsym(library: Object, name: *const c_char) -> Object;
   fn dlclose(library: Object) -> c_int;
   fn dladdr(address: *const c_void, owner: *mut Owner) -> c_int;
   pub fn dl_iterate_phdr(
      visit: unsafe extern "C" fn(*const c_void, usize, Object) -> c_int,
      data: Object,
   ) -> c_int;
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);
static API: AtomicPtr<Api> = AtomicPtr::new(ptr::null_mut());
static PIPEWIRE: OnceLock<PipeWire> = OnceLock::new();
static QUEUE_BUFFER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static OTHERS: [AtomicPtr<c_void>; 4] = [const { AtomicPtr::new(ptr::null_mut()) }; 4];

struct PipeWire {
   queue_buffer: usize,
   properties:   StreamProperties,
   property:     GetProperty,
}

impl PipeWire {
   fn open() -> Result<Self, String> {
      let name = std::env::var_os("DISCORD_PIPEWIRE_LIBRARY")
         .and_then(|name| CString::new(name.into_vec()).ok())
         .unwrap_or_else(|| c"libpipewire-0.3.so.0".to_owned());
      let library = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
      if library.is_null() {
         return Err("PipeWire is not installed".to_owned());
      }
      let find = |name: &CStr| {
         let found = unsafe { dlsym(library, name.as_ptr()) };
         if found.is_null() {
            Err(format!("PipeWire has no {}", name.to_string_lossy()))
         } else {
            Ok(found)
         }
      };
      Ok(Self {
         queue_buffer: find(c"pw_stream_queue_buffer")?.expose_provenance(),
         properties:   unsafe {
            std::mem::transmute::<Object, StreamProperties>(find(c"pw_stream_get_properties")?)
         },
         property:     unsafe {
            std::mem::transmute::<Object, GetProperty>(find(c"pw_properties_get")?)
         },
      })
   }
}

struct Other {
   filter:  Object,
   state:   State,
   changed: Changed,
}

unsafe extern "C" fn read_name(loaded: *const c_void, _size: usize, names: Object) -> c_int {
   unsafe {
      let name = CStr::from_ptr((*loaded.cast::<Loaded>()).name);
      if PLACES
         .iter()
         .any(|place| name.to_bytes().windows(place.len()).any(|part| part == *place))
      {
         (*names.cast::<Vec<CString>>()).push(name.to_owned());
      }
   }
   0
}

/// The file this copy is in. Its exported names can lead to another copy's, whichever was loaded
/// first, so in here only the private functions are used.
fn own_file() -> Option<CString> {
   let mut owner = Owner { file: ptr::null(), base: ptr::null_mut(), symbol: ptr::null(), at: ptr::null_mut() };
   let found = unsafe { dladdr((&raw const ACTIVE).cast(), &raw mut owner) };
   (found != 0 && !owner.file.is_null()).then(|| unsafe { CStr::from_ptr(owner.file) }.to_owned())
}

fn others() -> Vec<Other> {
   let own = own_file();
   let mut names = Vec::<CString>::new();
   unsafe { dl_iterate_phdr(read_name, (&raw mut names).cast()) };
   names
      .iter()
      .filter(|name| own.as_ref() != Some(*name))
      .filter_map(|name| unsafe {
         let library = dlopen(name.as_ptr(), RTLD_NOW | RTLD_NOLOAD);
         if library.is_null() {
            return None;
         }
         let [filter, state, changed] = [
            c"voices_output_filter",
            c"voices_output_state",
            c"voices_output_changed",
         ]
         .map(|name| dlsym(library, name.as_ptr()));
         dlclose(library);
         if filter.is_null() || state.is_null() || changed.is_null() {
            return None;
         }
         let other = Other {
            filter,
            state: std::mem::transmute::<Object, State>(state),
            changed: std::mem::transmute::<Object, Changed>(changed),
         };
         ((other.state)() != GONE).then_some(other)
      })
      .collect()
}

fn remember() -> Vec<Other> {
   let others = others();
   for (at, slot) in OTHERS.iter().enumerate() {
      let filter = others.get(at).map_or(ptr::null_mut(), |other| other.filter);
      slot.store(filter, Ordering::Release);
   }
   others
}

fn hold() -> Result<(), String> {
   let api = unsafe { API.load(Ordering::Acquire).as_ref() }.ok_or("not loaded")?;
   let pipewire = PIPEWIRE.get().ok_or("not loaded")?;
   for attempt in 0..TRIES {
      if attempt > 0 {
         thread::sleep(PAUSE);
      }
      if !ACTIVE.load(Ordering::Acquire)
         || HELD.load(Ordering::Acquire)
         || remember()
            .iter()
            .any(|other| unsafe { (other.state)() } == HOLDS)
      {
         return Ok(());
      }
      let status = unsafe {
         (api.hook)(
            api.context,
            ptr::with_exposed_provenance_mut(pipewire.queue_buffer),
            queue_buffer as QueueBuffer as Object,
            QUEUE_BUFFER.as_ptr(),
         )
      };
      if status == 0 {
         HELD.store(true, Ordering::Release);
         return Ok(());
      }
   }
   Err("Sunbird refused the sound hook".to_owned())
}

pub fn install(api: &Api) -> Result<(), String> {
   if api.version != ABI_VERSION {
      return Err(format!(
         "Sunbird speaks version {} and this library {ABI_VERSION}",
         api.version
      ));
   }
   if PIPEWIRE.get().is_none() {
      let _ = PIPEWIRE.set(PipeWire::open()?);
   }
   API.store(Box::into_raw(Box::new(*api)), Ordering::Release);
   HELD.store(false, Ordering::Release);
   ACTIVE.store(true, Ordering::Release);
   let held = hold();
   if held.is_err() {
      ACTIVE.store(false, Ordering::Release);
   }
   for other in remember() {
      unsafe { (other.changed)() };
   }
   held
}

pub fn remove() {
   ACTIVE.store(false, Ordering::Release);
   HELD.store(false, Ordering::Release);
   for other in remember() {
      unsafe { (other.changed)() };
   }
}

#[unsafe(no_mangle)]
pub extern "C" fn voices_output_state() -> i32 {
   if HELD.load(Ordering::Acquire) {
      HOLDS
   } else if ACTIVE.load(Ordering::Acquire) {
      LIVE
   } else {
      GONE
   }
}

/// Sunbird takes a leaving library's hook off right after telling it to
/// unload, so the one that takes over waits for that first.
#[unsafe(no_mangle)]
pub extern "C" fn voices_output_changed() {
   if remember()
      .iter()
      .any(|other| unsafe { (other.state)() } == HOLDS)
      || HELD.load(Ordering::Acquire)
   {
      return;
   }
   thread::spawn(|| {
      thread::sleep(PAUSE);
      if let (Err(reason), Some(api)) = (hold(), unsafe { API.load(Ordering::Acquire).as_ref() }) {
         api.say(0, &reason);
      }
   });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn voices_output_filter(stream: Object, buffer: *mut StreamBuffer) {
   unsafe {
      own_filter(stream, buffer);
   }
}

unsafe fn own_filter(stream: Object, buffer: *mut StreamBuffer) {
   unsafe {
      if crate::active() && plays_voices(stream) {
         filter(buffer);
      }
   }
}

unsafe extern "C" fn queue_buffer(stream: Object, buffer: *mut StreamBuffer) -> c_int {
   unsafe {
      if !crate::LAST {
         own_filter(stream, buffer);
      }
      for other in &OTHERS {
         let other = other.load(Ordering::Acquire);
         if !other.is_null() {
            std::mem::transmute::<Object, Filter>(other)(stream, buffer);
         }
      }
      if crate::LAST {
         own_filter(stream, buffer);
      }
      let original = QUEUE_BUFFER.load(Ordering::Acquire);
      std::mem::transmute::<Object, QueueBuffer>(original)(stream, buffer)
   }
}

unsafe fn plays_voices(stream: Object) -> bool {
   let Some(pipewire) = PIPEWIRE.get() else {
      return false;
   };
   unsafe {
      let properties = (pipewire.properties)(stream);
      if properties.is_null() {
         return false;
      }
      let name = (pipewire.property)(properties, c"node.name".as_ptr());
      !name.is_null() && CStr::from_ptr(name) == VOICE_STREAM
   }
}

unsafe fn filter(buffer: *mut StreamBuffer) {
   unsafe {
      let Some(buffer) = buffer.as_ref().and_then(|buffer| buffer.buffer.as_ref()) else {
         return;
      };
      if buffer.n_datas != 1 {
         return;
      }
      let Some(plane) = buffer.datas.as_ref() else {
         return;
      };
      let Some(chunk) = plane.chunk.as_ref() else {
         return;
      };
      if plane.data.is_null() || chunk.offset > plane.max_size {
         return;
      }
      let samples = plane.data.add(chunk.offset as usize);
      let bytes = chunk.size.min(plane.max_size - chunk.offset) as usize;
      match chunk.stride {
         8 if samples.cast::<[f32; 2]>().is_aligned() => {
            let frames = std::slice::from_raw_parts_mut(samples.cast::<[f32; 2]>(), bytes / 8);
            for frame in frames {
               *frame = crate::apply(*frame);
            }
         },
         4 if samples.cast::<[i16; 2]>().is_aligned() => {
            let frames = std::slice::from_raw_parts_mut(samples.cast::<[i16; 2]>(), bytes / 4);
            for frame in frames {
               *frame = crate::apply(frame.map(|sample| f32::from(sample) / 32_768.0))
                  .map(|sample| (sample * 32_768.0) as i16);
            }
         },
         _ => {},
      }
   }
}
