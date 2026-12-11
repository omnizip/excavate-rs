//! CAB parsing and stored extraction, exercised through the
//! `fixtures/simple_none.cab` fixture (assembled directly against the
//! cabinet wire format).

use cabriolet::cab::structures::CompressionMethod;
use cabriolet::{detect_bytes, Cabinet, Format};

const FIXTURE: &[u8] = include_bytes!("../../fixtures/simple_none.cab");

#[test]
fn detects_cab_format() {
    assert_eq!(detect_bytes(FIXTURE), Some(Format::Cab));
}

#[test]
fn parses_header_folders_and_files() {
    let cab = Cabinet::parse(FIXTURE.to_vec()).expect("parse");

    assert_eq!(cab.set_id, 0x1234);
    assert_eq!(cab.cabinet_index, 0);
    assert_eq!(cab.folders.len(), 1);
    assert_eq!(cab.folders[0].method, CompressionMethod::None);
    assert_eq!(cab.folders[0].data_blocks, 1);
    assert_eq!(cab.files.len(), 3);
    assert_eq!(
        cab.files
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["a/hello.txt", "bin/bb.bin", "c.txt"]
    );
}

#[test]
fn extracts_stored_files_with_exact_content() {
    let cab = Cabinet::parse(FIXTURE.to_vec()).expect("parse");

    let hello = cab.extract_file(0).expect("extract");
    assert_eq!(
        hello,
        "README first line for stored cab test\n"
            .repeat(4)
            .into_bytes()
    );

    let bin = cab.extract_file(1).expect("extract");
    assert_eq!(bin, b"second file content \xFF\xFE binary");

    let third = cab.extract_file(2).expect("extract");
    assert_eq!(third, b"third");
}

#[test]
fn rejects_truncated_input() {
    let short = &FIXTURE[..10];
    assert!(Cabinet::parse(short.to_vec()).is_err());
}

#[test]
fn rejects_bad_signature() {
    let mut data = FIXTURE.to_vec();
    data[0] = b'X';
    assert!(Cabinet::parse(data).is_err());
}
