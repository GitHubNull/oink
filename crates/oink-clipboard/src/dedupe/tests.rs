use super::*;
use crate::content::{Translator, tests::fixture};
use crate::model::*;
use oink_foundation::clipboard_dedupe::{Identity, Source, echo};
use std::{collections::HashMap, io, sync::Arc};

/// Native bytes per representation; text is UTF-8, images are PNG or BMP.
struct Board {
    inventory: Inventory,
    bytes: HashMap<RepresentationId, Vec<u8>>,
    /// Every representation opened, in order.
    reads: std::sync::Mutex<Vec<RepresentationId>>,
}
struct Decode;
impl Translator for Decode {
    fn standard(&self, rep: &Representation, bytes: &[u8]) -> io::Result<Vec<ClipData>> {
        Ok(match rep.standard {
            Some(StandardFormat::Text) => vec![ClipData::Text(String::from_utf8(bytes.to_vec()).unwrap())],
            Some(StandardFormat::Png) if bytes.starts_with(b"BM") => {
                let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Bmp)
                    .map_err(io::Error::other)?
                    .to_rgba8();
                vec![ClipData::Png(encode(image.width(), image.height(), image.as_raw()))]
            }
            Some(StandardFormat::Png) => vec![ClipData::Png(bytes.to_vec())],
            _ => vec![],
        })
    }
}
impl Provider for Board {
    fn inventory(&self) -> Inventory {
        self.inventory.clone()
    }
    fn open(&self, id: RepresentationId) -> io::Result<crate::FileReader> {
        self.reads.lock().unwrap().push(id);
        Ok(Box::new(io::Cursor::new(self.bytes[&id].clone())))
    }
    fn translator(&self) -> Arc<dyn Translator> {
        Arc::new(Decode)
    }
}
fn encode(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(rgba).unwrap();
    out
}
fn board(reps: Vec<(&str, Option<StandardFormat>, Vec<u8>)>) -> Board {
    let mut inventory = fixture().inventory();
    inventory.platform = ClipPlatform::Mac;
    inventory.roots.clear();
    let mut bytes = HashMap::new();
    inventory.items = vec![ContentItem {
        id: ItemId(0),
        file: None,
        virtual_files: false,
        representations: reps
            .into_iter()
            .enumerate()
            .map(|(index, (name, standard, data))| {
                let id = RepresentationId(index as u32 + 1);
                bytes.insert(id, data);
                Representation {
                    id,
                    format: NativeFormat::Mac(name.into()),
                    medium: Medium::Bytes,
                    aspect: 1,
                    index: -1,
                    standard,
                    data: RepresentationData::Reader {
                        size: ContentSize::Unknown,
                    },
                }
            })
            .collect(),
    }];
    Board {
        inventory,
        bytes,
        reads: Default::default(),
    }
}
fn rgba() -> Vec<u8> {
    (0..4 * 3 * 2).map(|n| (n * 11) as u8).collect()
}

#[test]
fn universal_clipboard_marker_means_external_and_is_not_content() {
    let local = board(vec![(
        "public.utf8-plain-text",
        Some(StandardFormat::Text),
        b"hi".to_vec(),
    )]);
    let remote = board(vec![
        ("public.utf8-plain-text", Some(StandardFormat::Text), b"hi\r\n".to_vec()),
        (UNIVERSAL_CLIPBOARD, None, vec![]),
        (SOURCE_ANNOTATION, None, b"com.apple.UIKit".to_vec()),
    ]);
    assert!(!external(&local.inventory));
    assert!(external(&remote.inventory));
    let current = Identity {
        fingerprint: fingerprint(&local, false),
        source: Source::Device(oink_foundation::DeviceId([1; 32])),
    };
    let new = fingerprint(&remote, true);
    assert_eq!(new.entries.len(), 1, "markers are metadata, not formats");
    // Promised data is never read: unknown, so never a duplicate.
    assert_eq!(new.entries[0].digest, None);
    assert_eq!(
        echo(&new, &current),
        Err(oink_foundation::clipboard_dedupe::Fresh::Unknown(DigestClass::Text))
    );
}

#[test]
fn oink_marker_round_trips_and_never_leaves_the_device() {
    let id = OfferId {
        clip: oink_foundation::content::ClipId {
            origin: oink_foundation::DeviceId([7; 32]),
            seq: 42,
        },
        generation: 43,
    };
    let bytes = marker(id).unwrap();
    assert_eq!(bytes.len(), MARKER_BYTES);
    assert_eq!(parse_marker(&bytes), Some(id));
    let mut padded = bytes.clone();
    padded.extend_from_slice(&[0; 12]);
    assert_eq!(parse_marker(&padded), Some(id), "HGLOBAL padding");
    assert_eq!(parse_marker(&bytes[..MARKER_BYTES - 1]), None);
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    assert_eq!(parse_marker(&wrong), None);
    assert_eq!(
        marker(OfferId {
            clip: oink_foundation::content::ClipId {
                origin: oink_foundation::DeviceId([0; 32]),
                seq: 1
            },
            generation: 1
        }),
        None
    );

    let provider = Arc::new(board(vec![
        ("public.utf8-plain-text", Some(StandardFormat::Text), b"t".to_vec()),
        (MARKER_MAC, None, bytes.clone()),
    ]));
    assert_eq!(read_marker(provider.as_ref()), Some(id));
    assert_eq!(
        from_inventory(&provider.inventory).entries.len(),
        1,
        "the marker is not a format"
    );
    let stripped = without_marker(provider).unwrap();
    assert!(
        stripped
            .inventory()
            .items
            .iter()
            .flat_map(|item| &item.representations)
            .all(|rep| !is_marker(&rep.format))
    );
    assert_eq!(read_marker(stripped.as_ref()), None);
    assert!(is_marker(&NativeFormat::WindowsRegistered("oink clip".into())));
}

/// The Linux clip marker and the X11 privacy atoms are metadata, never
/// compared content; atom names are case-sensitive.
#[test]
fn linux_marker_and_privacy_atoms_are_metadata_not_content() {
    let id = OfferId {
        clip: oink_foundation::content::ClipId {
            origin: oink_foundation::DeviceId([5; 32]),
            seq: 7,
        },
        generation: 8,
    };
    let mut provider = board(vec![
        ("text/plain;charset=utf-8", Some(StandardFormat::Text), b"t".to_vec()),
        (MARKER_LINUX, None, marker(id).unwrap()),
        ("x-kde-passwordManagerHint", None, crate::formats::LINUX_SECRET.to_vec()),
    ]);
    provider.inventory.platform = ClipPlatform::Linux;
    for rep in &mut provider.inventory.items[0].representations {
        let NativeFormat::Mac(name) = &rep.format else {
            unreachable!()
        };
        rep.format = NativeFormat::LinuxAtom(name.clone());
    }
    assert_eq!(read_marker(&provider), Some(id));
    assert_eq!(
        from_inventory(&provider.inventory).entries.len(),
        1,
        "marker and privacy atoms are metadata"
    );
    let stripped = without_marker(Arc::new(provider)).unwrap();
    assert_eq!(read_marker(stripped.as_ref()), None);
    assert!(is_marker(&NativeFormat::LinuxAtom(MARKER_LINUX.into())));
    assert!(!is_marker(&NativeFormat::LinuxAtom("Application/X-Oink-Clip".into())));
}

/// Universal Clipboard brings another Mac's Oink write back to this Mac
/// next to promised content (oinkvm/oink#35). Only the marker is read and
/// it names the clip; the promised content is never opened.
#[test]
fn universal_clipboard_write_back_is_recognised_by_marker_reading_only_the_marker() {
    let id = OfferId {
        clip: oink_foundation::content::ClipId {
            origin: oink_foundation::DeviceId([3; 32]),
            seq: 9,
        },
        generation: 9,
    };
    let provider = Arc::new(board(vec![
        ("public.png", Some(StandardFormat::Png), encode(3, 2, &rgba())),
        (UNIVERSAL_CLIPBOARD, None, Vec::new()),
        (MARKER_MAC, None, marker(id).unwrap()),
    ]));
    assert!(external(&provider.inventory));
    assert_eq!(read_marker(provider.as_ref()), Some(id));
    assert_eq!(
        *provider.reads.lock().unwrap(),
        [RepresentationId(3)],
        "only the marker"
    );
    let new = fingerprint(provider.as_ref(), true);
    assert_eq!(new.entries.len(), 1);
    assert_eq!((new.entries[0].digest, new.entries[0].dimensions), (None, None));
    assert_eq!(provider.reads.lock().unwrap().len(), 1, "promised content is not read");
}

/// A previous local copy compared with a synchronizer's rewrite of it.
#[test]
fn captured_local_content_compares_by_format_subset() {
    let copied = board(vec![
        ("public.utf8-plain-text", Some(StandardFormat::Text), b"a\nb\n".to_vec()),
        ("public.html", Some(StandardFormat::Html), b"<b>a</b>".to_vec()),
        ("com.example.private", None, b"app".to_vec()),
    ]);
    let previous = Identity {
        fingerprint: fingerprint(&copied, false),
        source: Source::Device(oink_foundation::DeviceId([1; 32])),
    };
    assert_eq!(
        copied.reads.lock().unwrap().len(),
        1,
        "one text read; HTML/private by metadata"
    );
    // Plain text only, CRLF, plus a synchronizer's own tag: a subset.
    let rewritten = board(vec![
        ("public.utf8-plain-text", Some(StandardFormat::Text), b"a\r\nb".to_vec()),
        ("com.vendor.sync-tag", None, b"x".to_vec()),
    ]);
    assert_eq!(echo(&fingerprint(&rewritten, false), &previous), Ok(()));
    let prefix = board(vec![(
        "public.utf8-plain-text",
        Some(StandardFormat::Text),
        b"a".to_vec(),
    )]);
    assert_eq!(
        echo(&fingerprint(&prefix, false), &previous),
        Err(oink_foundation::clipboard_dedupe::Fresh::Differs(DigestClass::Text))
    );
    let richer = board(vec![
        ("public.utf8-plain-text", Some(StandardFormat::Text), b"a\nb".to_vec()),
        ("public.rtf", Some(StandardFormat::Rtf), b"{\\rtf1 a}".to_vec()),
    ]);
    assert_eq!(
        echo(&fingerprint(&richer, false), &previous),
        Err(oink_foundation::clipboard_dedupe::Fresh::Missing(DigestClass::Rtf))
    );
}

#[test]
fn reencoded_bitmaps_have_the_same_pixel_digest() {
    let png = board(vec![("public.png", Some(StandardFormat::Png), encode(3, 2, &rgba()))]);
    let mut bmp = Vec::new();
    image::RgbaImage::from_raw(3, 2, rgba())
        .unwrap()
        .write_to(&mut io::Cursor::new(&mut bmp), image::ImageFormat::Bmp)
        .unwrap();
    let tiffish = board(vec![("public.tiff", Some(StandardFormat::Png), bmp)]);
    let a = fingerprint(&png, false);
    let b = fingerprint(&tiffish, false);
    assert_eq!(a.entries[0].dimensions, Some((3, 2)));
    assert!(a.entries[0].digest.is_some());
    assert_eq!(a.entries[0].digest, b.entries[0].digest);
    // A promised (external) image is never read.
    assert_eq!(fingerprint(&png, true).entries[0].digest, None);
    let mut other = rgba();
    other[0] ^= 1;
    let changed = board(vec![("public.png", Some(StandardFormat::Png), encode(3, 2, &other))]);
    assert_ne!(fingerprint(&changed, false).entries[0].digest, a.entries[0].digest);
}

/// Real AppKit capture on a private named pasteboard: the Universal
/// Clipboard marker type is recognised, and its text is not read.
#[cfg(target_os = "macos")]
#[test]
fn native_pasteboard_universal_clipboard_marker_is_recognised() {
    use objc2::{rc::autoreleasepool, runtime::ProtocolObject};
    use objc2_app_kit::{NSPasteboard, NSPasteboardItem};
    use objc2_foundation::{NSArray, NSData, NSString};
    let name = format!("com.hachiwii.oink.test.dedupe.{}", std::process::id());
    let write = |marker: bool, text: &str| {
        autoreleasepool(|_| {
            let pb = NSPasteboard::pasteboardWithName(&NSString::from_str(&name));
            pb.clearContents();
            let item = NSPasteboardItem::new();
            item.setString_forType(&NSString::from_str(text), &NSString::from_str("public.utf8-plain-text"));
            if marker {
                item.setData_forType(&NSData::new(), &NSString::from_str(UNIVERSAL_CLIPBOARD));
            }
            assert!(pb.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::from_retained(item)])));
        })
    };
    let backend = crate::named_pasteboard_backend(&name).unwrap();
    let data = tempfile::tempdir().unwrap();
    write(false, "copied on this Mac\n");
    let local = backend.capture(data.path()).unwrap().content.unwrap();
    assert!(!external(&local.inventory()));
    let local = fingerprint(local.as_ref(), false);
    write(true, "copied on this Mac\r\n");
    let remote = backend.capture(data.path()).unwrap().content.unwrap();
    assert!(external(&remote.inventory()));
    let remote = fingerprint(remote.as_ref(), true);
    assert!(remote.entries.iter().all(|e| e.class == DigestClass::Text));
    let current = Identity {
        fingerprint: local,
        source: Source::Device(oink_foundation::DeviceId([1; 32])),
    };
    assert!(
        remote.entries.iter().all(|e| e.digest.is_none()),
        "promised data is not read"
    );
    assert!(echo(&remote, &current).is_err());
    autoreleasepool(|_| {
        NSPasteboard::pasteboardWithName(&NSString::from_str(&name)).clearContents();
    });
}
