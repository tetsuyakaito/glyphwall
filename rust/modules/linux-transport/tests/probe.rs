use glyphfall_linux_transport::*;
use std::{env, ffi::OsStr};
extern "C" {
    fn set_mock(mode: i32, n: i32);
    fn get_mock(key: i32) -> i32;
    fn mock_path() -> *const i8;
}
fn main() {
    let args: Vec<_> = env::args().collect();
    let a = |i: usize| args[i].parse::<i32>().unwrap();
    let k = &args[1];
    let result: Result<String, String> = match k.as_str() {
        "runtime" => runtime().map(|p| p.as_os_str().to_string_lossy().into()),
        "xdg" => xdg_path(a(2) != 0).map(|p| p.as_os_str().to_string_lossy().into()),
        "address" => address_length_check(OsStr::new(&args[2])).map(|()| format!("1:{}", args[2])),
        "open" => {
            if a(2) != 0 {
                unsafe { set_mock(a(3), 0) }
            }
            Client::open(a(4) != 0).map(|_| "ok".into())
        }
        "client" => {
            unsafe { set_mock(a(2), a(3)) };
            Client::open(false)
                .and_then(|c| c.request(br#"{"args":["stop"],"version":1}"#))
                .map(|_| "ok".into())
        }
        "peer" => {
            unsafe { set_mock(1, 2) };
            let n = a(2) as usize;
            let mut body = vec![b'a'; n + 2];
            body[0] = b'"';
            body[n + 1] = b'"';
            Client::open(false)
                .and_then(|c| c.request(&body))
                .map(|_| "ok".into())
        }
        _ => panic!(),
    };
    print!("{}", result.unwrap_or_else(|e| format!("ERR:{e}")));
    unsafe {
        if k == "open" && a(2) != 0 {
            print!(
                "|{},{},{},{}",
                get_mock(0),
                get_mock(1),
                get_mock(2),
                std::ffi::CStr::from_ptr(mock_path()).to_string_lossy()
            );
        }
        if k == "client" {
            print!(
                "|{},{},{},{},{}",
                get_mock(3),
                get_mock(4),
                get_mock(5),
                get_mock(6),
                get_mock(7)
            );
        }
        if k == "peer" {
            print!("|{},{}", get_mock(3), get_mock(6));
        }
    }
    println!()
}
