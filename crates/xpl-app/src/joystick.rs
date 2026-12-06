//! Native USB HID Joystick / HOTAS / Yoke / Rudder Pedal manager.
//!
//! Uses macOS `IOKit.framework` (`IOHIDManager`) with zero external crate dependencies
//! to discover connected USB HID Joysticks, Gamepads, and Multi-Axis Flight Controllers
//! and poll live analog axes (Roll/X, Pitch/Y, Yaw/Rz, Throttle/Z or Slider).

use xpl_config::JoystickConfig;

#[derive(Debug, Clone, Default)]
pub struct JoystickAxes {
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub throttle: Option<f32>,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct ConnectedJoystick {
    pub name: String,
    pub vendor_id: u32,
    pub product_id: u32,
}

#[cfg(target_os = "macos")]
mod macos_hid {
    use super::*;
    use std::ffi::{c_char, c_void, CStr};

    type CFAllocatorRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFSetRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFTypeRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFIndex = isize;
    type IOHIDManagerRef = *mut c_void;
    type IOHIDDeviceRef = *mut c_void;
    type IOHIDElementRef = *mut c_void;
    type IOHIDValueRef = *mut c_void;
    type IOReturn = i32;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT32_TYPE: CFIndex = 3;

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOHIDManagerCreate(allocator: CFAllocatorRef, options: u32) -> IOHIDManagerRef;
        fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: CFDictionaryRef);
        fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> IOReturn;
        fn IOHIDManagerClose(manager: IOHIDManagerRef, options: u32) -> IOReturn;
        fn IOHIDManagerCopyDevices(manager: IOHIDManagerRef) -> CFSetRef;
        fn IOHIDDeviceGetProperty(device: IOHIDDeviceRef, key: CFStringRef) -> CFTypeRef;
        fn IOHIDDeviceConformsTo(device: IOHIDDeviceRef, usage_page: u32, usage: u32) -> u8;
        fn IOHIDDeviceCopyMatchingElements(
            device: IOHIDDeviceRef,
            matching: CFDictionaryRef,
            options: u32,
        ) -> CFArrayRef;
        fn IOHIDDeviceGetValue(
            device: IOHIDDeviceRef,
            element: IOHIDElementRef,
            value: *mut IOHIDValueRef,
        ) -> IOReturn;
        fn IOHIDElementGetUsagePage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetUsage(element: IOHIDElementRef) -> u32;
        fn IOHIDElementGetLogicalMin(element: IOHIDElementRef) -> CFIndex;
        fn IOHIDElementGetLogicalMax(element: IOHIDElementRef) -> CFIndex;
        fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> CFIndex;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFSetGetCount(the_set: CFSetRef) -> CFIndex;
        fn CFSetGetValues(the_set: CFSetRef, values: *mut *const c_void);
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
        fn CFStringCreateWithCString(
            alloc: CFAllocatorRef,
            c_str: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: u32,
        ) -> u8;
        fn CFNumberGetValue(
            number: CFNumberRef,
            the_type: CFIndex,
            value_ptr: *mut c_void,
        ) -> u8;
        fn CFRelease(cf: CFTypeRef);
    }

    pub struct HidBackend {
        manager: IOHIDManagerRef,
        pub devices: Vec<ConnectedJoystick>,
    }

    impl HidBackend {
        pub fn new() -> Self {
            unsafe {
                let manager = IOHIDManagerCreate(std::ptr::null(), 0);
                if manager.is_null() {
                    return Self {
                        manager: std::ptr::null_mut(),
                        devices: Vec::new(),
                    };
                }
                IOHIDManagerSetDeviceMatching(manager, std::ptr::null());
                let _ = IOHIDManagerOpen(manager, 0);
                let mut backend = Self {
                    manager,
                    devices: Vec::new(),
                };
                backend.refresh_devices();
                backend
            }
        }

        pub fn refresh_devices(&mut self) {
            self.devices.clear();
            if self.manager.is_null() {
                return;
            }
            unsafe {
                let set = IOHIDManagerCopyDevices(self.manager);
                if set.is_null() {
                    return;
                }
                let count = CFSetGetCount(set) as usize;
                let mut devs = vec![std::ptr::null(); count];
                if count > 0 {
                    CFSetGetValues(set, devs.as_mut_ptr());
                }
                let k_prod = cf_str(b"Product\0");
                let k_vid = cf_str(b"VendorID\0");
                let k_pid = cf_str(b"ProductID\0");

                for &dev_ptr in &devs {
                    let dev = dev_ptr as IOHIDDeviceRef;
                    // Generic Desktop (0x01): Joystick (0x04), GamePad (0x05), MultiAxis (0x08)
                    let is_flight_ctrl = IOHIDDeviceConformsTo(dev, 0x01, 0x04) != 0
                        || IOHIDDeviceConformsTo(dev, 0x01, 0x05) != 0
                        || IOHIDDeviceConformsTo(dev, 0x01, 0x08) != 0;
                    if !is_flight_ctrl {
                        continue;
                    }
                    let name = get_string_prop(dev, k_prod)
                        .unwrap_or_else(|| "USB Flight Controller".to_string());
                    let vendor_id = get_int_prop(dev, k_vid).unwrap_or(0) as u32;
                    let product_id = get_int_prop(dev, k_pid).unwrap_or(0) as u32;
                    self.devices.push(ConnectedJoystick {
                        name,
                        vendor_id,
                        product_id,
                    });
                }

                CFRelease(k_prod);
                CFRelease(k_vid);
                CFRelease(k_pid);
                CFRelease(set);
            }
        }

        pub fn poll(&self, cfg: &JoystickConfig) -> JoystickAxes {
            let mut out = JoystickAxes::default();
            if !cfg.enabled || self.manager.is_null() || self.devices.is_empty() {
                return out;
            }
            unsafe {
                let set = IOHIDManagerCopyDevices(self.manager);
                if set.is_null() {
                    return out;
                }
                let count = CFSetGetCount(set) as usize;
                let mut devs = vec![std::ptr::null(); count];
                if count > 0 {
                    CFSetGetValues(set, devs.as_mut_ptr());
                }
                for &dev_ptr in &devs {
                    let dev = dev_ptr as IOHIDDeviceRef;
                    let is_flight_ctrl = IOHIDDeviceConformsTo(dev, 0x01, 0x04) != 0
                        || IOHIDDeviceConformsTo(dev, 0x01, 0x05) != 0
                        || IOHIDDeviceConformsTo(dev, 0x01, 0x08) != 0;
                    if !is_flight_ctrl {
                        continue;
                    }
                    let elems = IOHIDDeviceCopyMatchingElements(dev, std::ptr::null(), 0);
                    if elems.is_null() {
                        continue;
                    }
                    let n = CFArrayGetCount(elems);
                    for i in 0..n {
                        let elem = CFArrayGetValueAtIndex(elems, i) as IOHIDElementRef;
                        let page = IOHIDElementGetUsagePage(elem);
                        if page != 0x01 && page != 0x02 {
                            continue;
                        }
                        let usage = IOHIDElementGetUsage(elem);
                        let min_v = IOHIDElementGetLogicalMin(elem) as f32;
                        let max_v = IOHIDElementGetLogicalMax(elem) as f32;
                        if (max_v - min_v).abs() < 4.0 {
                            continue;
                        }
                        let mut val_ref: IOHIDValueRef = std::ptr::null_mut();
                        if IOHIDDeviceGetValue(dev, elem, &mut val_ref) != 0 || val_ref.is_null() {
                            continue;
                        }
                        let raw_i = IOHIDValueGetIntegerValue(val_ref) as f32;
                        let norm_01 = ((raw_i - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
                        let norm_bi = norm_01 * 2.0 - 1.0;

                        match (page, usage) {
                            // X -> Roll
                            (0x01, 0x30) => {
                                out.roll = cfg.apply_axis(norm_bi);
                                out.active = true;
                            }
                            // Y -> Pitch
                            (0x01, 0x31) => {
                                let p = if cfg.invert_pitch { -norm_bi } else { norm_bi };
                                out.pitch = cfg.apply_axis(p);
                                out.active = true;
                            }
                            // Rz -> Yaw / Rudder twist
                            (0x01, 0x35) => {
                                out.yaw = cfg.apply_axis(norm_bi);
                                out.active = true;
                            }
                            // Z or Slider or Simulation Throttle (0x02, 0xBB) -> Throttle
                            (0x01, 0x32) | (0x01, 0x36) | (0x02, 0xBB) => {
                                let t = if cfg.invert_throttle {
                                    norm_01
                                } else {
                                    1.0 - norm_01
                                };
                                out.throttle = Some(t.clamp(0.0, 1.0));
                                out.active = true;
                            }
                            _ => {}
                        }
                    }
                    CFRelease(elems);
                }
                CFRelease(set);
            }
            out
        }
    }

    impl Drop for HidBackend {
        fn drop(&mut self) {
            if !self.manager.is_null() {
                unsafe {
                    let _ = IOHIDManagerClose(self.manager, 0);
                    CFRelease(self.manager);
                }
            }
        }
    }

    unsafe fn cf_str(bytes: &[u8]) -> CFStringRef {
        CFStringCreateWithCString(
            std::ptr::null(),
            bytes.as_ptr() as *const c_char,
            K_CF_STRING_ENCODING_UTF8,
        )
    }

    unsafe fn get_string_prop(dev: IOHIDDeviceRef, key: CFStringRef) -> Option<String> {
        let prop = IOHIDDeviceGetProperty(dev, key);
        if prop.is_null() {
            return None;
        }
        let mut buf = [0i8; 128];
        if CFStringGetCString(
            prop,
            buf.as_mut_ptr(),
            buf.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
        ) != 0
        {
            CStr::from_ptr(buf.as_ptr()).to_str().ok().map(str::to_string)
        } else {
            None
        }
    }

    unsafe fn get_int_prop(dev: IOHIDDeviceRef, key: CFStringRef) -> Option<i32> {
        let prop = IOHIDDeviceGetProperty(dev, key);
        if prop.is_null() {
            return None;
        }
        let mut out = 0i32;
        if CFNumberGetValue(
            prop,
            K_CF_NUMBER_SINT32_TYPE,
            (&mut out as *mut i32) as *mut c_void,
        ) != 0
        {
            Some(out)
        } else {
            None
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod stub_hid {
    use super::*;
    pub struct HidBackend {
        pub devices: Vec<ConnectedJoystick>,
    }
    impl HidBackend {
        pub fn new() -> Self {
            Self {
                devices: Vec::new(),
            }
        }
        pub fn refresh_devices(&mut self) {}
        pub fn poll(&self, _cfg: &JoystickConfig) -> JoystickAxes {
            JoystickAxes::default()
        }
    }
}

#[cfg(target_os = "macos")]
use macos_hid::HidBackend;
#[cfg(not(target_os = "macos"))]
use stub_hid::HidBackend;

pub struct JoystickManager {
    backend: HidBackend,
    pub last_axes: JoystickAxes,
}

impl JoystickManager {
    pub fn new() -> Self {
        Self {
            backend: HidBackend::new(),
            last_axes: JoystickAxes::default(),
        }
    }

    pub fn devices(&self) -> &[ConnectedJoystick] {
        &self.backend.devices
    }

    pub fn refresh(&mut self) {
        self.backend.refresh_devices();
    }

    pub fn poll(&mut self, cfg: &JoystickConfig) -> JoystickAxes {
        let axes = self.backend.poll(cfg);
        self.last_axes = axes.clone();
        axes
    }
}
