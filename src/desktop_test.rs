use super::*;

#[test]
fn base64_pads_each_remainder() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foob"), "Zm9vYg==");
    assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
}

#[test]
fn copy_writes_the_clipboard_sequence() {
    let mut out = Vec::new();
    copy(&mut out, "https://g.example/tasks/151").unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\x1b]52;c;aHR0cHM6Ly9nLmV4YW1wbGUvdGFza3MvMTUx\x07"
    );
}
