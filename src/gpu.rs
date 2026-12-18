use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};

type CfRef = *const c_void;
type IoObject = u32;

const UTF8: u32 = 0x0800_0100;
const SINT64: isize = 4;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CfRef;
    fn IOServiceGetMatchingServices(port: u32, matching: CfRef, iterator: *mut IoObject) -> i32;
    fn IORegistryEntryGetChildIterator(
        entry: IoObject,
        plane: *const c_char,
        iterator: *mut IoObject,
    ) -> i32;
    fn IORegistryEntryCreateCFProperty(
        entry: IoObject,
        key: CfRef,
        allocator: CfRef,
        options: u32,
    ) -> CfRef;
    fn IOIteratorNext(iterator: IoObject) -> IoObject;
    fn IOObjectRelease(object: IoObject) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CfRef, text: *const c_char, encoding: u32) -> CfRef;
    fn CFStringGetCString(string: CfRef, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFGetTypeID(value: CfRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFArrayGetCount(array: CfRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CfRef, index: isize) -> CfRef;
    fn CFDictionaryGetValue(dictionary: CfRef, key: CfRef) -> CfRef;
    fn CFNumberGetValue(number: CfRef, kind: isize, value: *mut c_void) -> u8;
    fn CFRelease(value: CfRef);
}

pub struct GpuReader {
    creator: CfRef,
    app_usage: CfRef,
    gpu_time: CfRef,
}

unsafe impl Send for GpuReader {}

impl GpuReader {
    pub fn new() -> Self {
        let key = |name: &CStr| unsafe {
            CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8)
        };
        Self {
            creator: key(c"IOUserClientCreator"),
            app_usage: key(c"AppUsage"),
            gpu_time: key(c"accumulatedGPUTime"),
        }
    }

    pub fn read(&self, times: &mut HashMap<u32, u64>) {
        times.clear();
        unsafe {
            let mut accelerators = 0;
            if IOServiceGetMatchingServices(
                0,
                IOServiceMatching(c"IOAccelerator".as_ptr()),
                &mut accelerators,
            ) != 0
            {
                return;
            }
            loop {
                let accelerator = IOIteratorNext(accelerators);
                if accelerator == 0 {
                    break;
                }
                let mut clients = 0;
                if IORegistryEntryGetChildIterator(accelerator, c"IOService".as_ptr(), &mut clients)
                    == 0
                {
                    loop {
                        let client = IOIteratorNext(clients);
                        if client == 0 {
                            break;
                        }
                        if let Some((pid, time)) = self.client(client) {
                            *times.entry(pid).or_default() += time;
                        }
                        IOObjectRelease(client);
                    }
                    IOObjectRelease(clients);
                }
                IOObjectRelease(accelerator);
            }
            IOObjectRelease(accelerators);
        }
    }

    unsafe fn client(&self, client: IoObject) -> Option<(u32, u64)> {
        unsafe {
            let creator = Owned::new(IORegistryEntryCreateCFProperty(
                client,
                self.creator,
                std::ptr::null(),
                0,
            ))?;
            if CFGetTypeID(creator.0) != CFStringGetTypeID() {
                return None;
            }
            let mut buffer = [0 as c_char; 96];
            if CFStringGetCString(creator.0, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) == 0 {
                return None;
            }
            let text = CStr::from_ptr(buffer.as_ptr()).to_str().ok()?;
            let pid = text.strip_prefix("pid ")?.split(',').next()?.trim().parse().ok()?;

            let usage = Owned::new(IORegistryEntryCreateCFProperty(
                client,
                self.app_usage,
                std::ptr::null(),
                0,
            ))?;
            if CFGetTypeID(usage.0) != CFArrayGetTypeID() {
                return None;
            }
            let mut total = 0u64;
            for index in 0..CFArrayGetCount(usage.0) {
                let entry = CFArrayGetValueAtIndex(usage.0, index);
                if entry.is_null() || CFGetTypeID(entry) != CFDictionaryGetTypeID() {
                    continue;
                }
                let number = CFDictionaryGetValue(entry, self.gpu_time);
                if number.is_null() || CFGetTypeID(number) != CFNumberGetTypeID() {
                    continue;
                }
                let mut value = 0i64;
                if CFNumberGetValue(number, SINT64, (&raw mut value).cast()) != 0 {
                    total += value.max(0) as u64;
                }
            }
            Some((pid, total))
        }
    }
}

struct Owned(CfRef);

impl Owned {
    fn new(value: CfRef) -> Option<Self> {
        (!value.is_null()).then_some(Self(value))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
