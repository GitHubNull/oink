use super::*;
use super::*;

#[test]
fn catcher_geometry_extends_along_the_near_edge_and_clamps() {
    let root = (1920, 1080);
    assert_eq!(catcher_geometry(Point::new(2.0, 500.0), root), (0, 468, 8, 64));
    assert_eq!(catcher_geometry(Point::new(1918.0, 500.0), root), (1912, 468, 8, 64));
    assert_eq!(catcher_geometry(Point::new(900.0, 1.0), root), (868, 0, 64, 8));
    assert_eq!(catcher_geometry(Point::new(900.0, 1078.0), root), (868, 1072, 64, 8));
    assert_eq!(catcher_geometry(Point::new(1.0, 3.0), root), (0, 0, 8, 64));
    assert_eq!(catcher_geometry(Point::new(0.0, 1075.0), root), (0, 1016, 8, 64));
    assert_eq!(catcher_geometry(Point::new(100.0, 100.0), root), (96, 68, 8, 64));
}

#[test]
fn text_translation_decodes_latin1_and_drops_bad_png() {
    assert_eq!(
        translate_item(atoms::STRING, b"A\xe9"),
        vec![ClipData::Text("A\u{e9}".into())]
    );
    assert_eq!(translate_item(atoms::UTF8, "hi".as_bytes()), vec![ClipData::Text("hi".into())]);
    assert!(translate_item(atoms::IMAGE_PNG, b"notpng").is_empty());
    assert!(translate_item(atoms::URI_LIST, b"file:///x").is_empty());
}

fn offer_id() -> oink_foundation::content::OfferId {
    oink_foundation::content::OfferId {
        clip: oink_foundation::content::ClipId { origin: oink_foundation::DeviceId([7; 32]), seq: 3 },
        generation: 3,
    }
}

#[test]
fn a_captured_offer_rebuilds_a_wanted_inventory_on_any_peer() {
    let inventory = Inventory {
        id: offer_id(),
        platform: ClipPlatform::Linux,
        items: vec![ContentItem {
            id: ItemId(0),
            virtual_files: false,
            file: None,
            representations: vec![
                representation(1, atoms::UTF8, Some(StandardFormat::Text), 5),
                representation(2, "text/html", Some(StandardFormat::Html), 7),
                representation(3, atoms::IMAGE_PNG, Some(StandardFormat::Png), 9),
            ],
        }],
        roots: Vec::new(),
    };
    inventory.validate().unwrap();
    let mut items = vec![ClipData::Text("hi".into())];
    ship_native(&mut items, &inventory);
    let rebuilt = content::inventory(inventory.id, &items).unwrap().expect("native item");
    assert_eq!(rebuilt.platform, ClipPlatform::Linux);
    assert_eq!(rebuilt.items[0].representations.len(), 3);
    for target in [ClipPlatform::Windows, ClipPlatform::Mac, ClipPlatform::Linux] {
        assert_eq!(rebuilt.wanted(target).count(), 3, "{target:?}");
    }
    // The wire round trip any peer performs keeps every standard tag.
    let wire = crate::wire::inventory(&rebuilt).unwrap();
    let decoded = crate::wire::local_inventory(&wire).unwrap();
    assert_eq!(decoded.wanted(ClipPlatform::Windows).count(), 3);
}

#[test]
fn a_files_only_capture_still_ships_its_roots() {
    use crate::model::{FileNode, NodeKind};
    let inventory = Inventory {
        id: offer_id(),
        platform: ClipPlatform::Linux,
        items: vec![ContentItem { id: ItemId(0), virtual_files: false, file: None, representations: Vec::new() }],
        roots: Vec::new(),
    };
    let root = FileNode {
        id: NodeId(1),
        parent: None,
        name: "dir".into(),
        kind: NodeKind::Directory,
        size: ContentSize::Known(0),
        version: 1,
        modified_ms: None,
        exec_bits: None,
    };
    let mut items = vec![ClipData::FileRoots(vec![root])];
    ship_native(&mut items, &inventory);
    let rebuilt = content::inventory(inventory.id, &items).unwrap().expect("native item");
    assert!(!rebuilt.namespace_roots_for(ClipPlatform::Windows).is_empty());
}
