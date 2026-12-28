use crate::LibraryDb;
use inkling_protocol::rpc::{CreateNoteInput, CreateSpaceInput, UpdateSpaceInput};
use inkling_protocol::{SpaceColor, SpaceKind, SpaceQuery};

#[tokio::test]
async fn spaces_lifecycle_keeps_items_and_restores_atomically() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let note = db
        .create_note(CreateNoteInput {
            title: Some("Design".to_owned()),
            body: "tokens".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");

    let s1 = db
        .create_space(CreateSpaceInput {
            name: "Reading".to_owned(),
            color: Some(SpaceColor::Green),
            query: None,
            kind: Some(SpaceKind::Regular),
        })
        .await
        .expect("s1");
    let s2 = db
        .create_space(CreateSpaceInput {
            name: "Videos".to_owned(),
            color: Some(SpaceColor::Purple),
            query: Some(SpaceQuery {
                text: None,
                kind: Some("Video".to_owned()),
            }),
            kind: Some(SpaceKind::Smart),
        })
        .await
        .expect("s2");

    let added = db
        .add_many_to_space(&s1.id, &[note.detail.id.clone(), "missing".to_owned()])
        .await
        .expect("add many");
    assert_eq!(added, vec![note.detail.id.clone()]);
    assert_eq!(
        db.item_spaces(&note.detail.id).await.expect("spaces"),
        vec![s1.id.clone()]
    );

    let swapped = db.swap_spaces(&s1.id, &s2.id).await.expect("swap");
    assert_eq!(swapped[0].id, s2.id);
    assert_eq!(swapped[1].id, s1.id);
    assert_eq!(swapped[1].item_count, Some(1));

    let snap = db
        .delete_space(&s1.id)
        .await
        .expect("delete")
        .expect("snapshot");
    // Deleting a Space keeps its items intact!
    assert!(db.get_item(&note.detail.id).await.expect("get").is_some());

    let restored = db.restore_space(snap).await.expect("restore");
    assert_eq!(restored.len(), 2);
    assert_eq!(
        db.item_spaces(&note.detail.id).await.expect("restored"),
        vec![s1.id]
    );
}

#[tokio::test]
async fn delete_space_and_remove_items_from_space_are_idempotent_on_absent_ids() {
    let db = LibraryDb::open_in_memory().await.expect("open");

    // Deleting an unknown space returns Ok(None) cleanly.
    assert!(
        db.delete_space("nonexistent-space")
            .await
            .expect("absent delete")
            .is_none()
    );

    let regular = db
        .create_space(CreateSpaceInput {
            name: "Regular".to_owned(),
            color: None,
            query: None,
            kind: Some(SpaceKind::Regular),
        })
        .await
        .expect("regular");
    let smart = db
        .create_space(CreateSpaceInput {
            name: "Smart".to_owned(),
            color: None,
            query: None,
            kind: Some(SpaceKind::Smart),
        })
        .await
        .expect("smart");
    let note = db
        .create_note(CreateNoteInput {
            title: Some("Item".to_owned()),
            body: "body".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");

    db.add_to_space(&regular.id, &note.detail.id)
        .await
        .expect("add");

    // Removing a mix of present, duplicate, and absent item IDs succeeds idempotently.
    let removed_regular = db
        .remove_items_from_space(
            &regular.id,
            &[
                note.detail.id.clone(),
                note.detail.id.clone(),
                "missing-item".to_owned(),
            ],
        )
        .await
        .expect("remove regular");
    assert_eq!(removed_regular, vec![note.detail.id.clone()]);
    assert_eq!(
        db.remove_items_from_space(&regular.id, std::slice::from_ref(&note.detail.id))
            .await
            .expect("second remove regular")
            .len(),
        0
    );

    // Smart space ignores absent item IDs instead of triggering a foreign-key error.
    let removed_smart = db
        .remove_items_from_space(
            &smart.id,
            &["missing-item".to_owned(), note.detail.id.clone()],
        )
        .await
        .expect("remove smart");
    assert_eq!(removed_smart, vec![note.detail.id.clone()]);
    assert_eq!(
        db.remove_items_from_space(&smart.id, std::slice::from_ref(&note.detail.id))
            .await
            .expect("second remove smart")
            .len(),
        0
    );

    // Removing from an absent space is also a no-op.
    assert_eq!(
        db.remove_items_from_space("missing-space", &[note.detail.id])
            .await
            .expect("missing space")
            .len(),
        0
    );

    // Deleting an existing space twice returns Some first, then None.
    assert!(db.delete_space(&regular.id).await.expect("del 1").is_some());
    assert!(db.delete_space(&regular.id).await.expect("del 2").is_none());
}

#[tokio::test]
async fn list_spaces_and_update_space_count_only_active_items_via_sql_join() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let n1 = db
        .create_note(CreateNoteInput {
            title: Some("Active 1".to_owned()),
            body: "a".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n1");
    let n2 = db
        .create_note(CreateNoteInput {
            title: Some("Active 2".to_owned()),
            body: "b".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n2");
    let archived = db
        .create_note(CreateNoteInput {
            title: Some("Archived".to_owned()),
            body: "c".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("archived");
    db.set_archived(&archived.detail.id, true)
        .await
        .expect("archive");

    let reg_populated = db
        .create_space(CreateSpaceInput {
            name: "Populated".to_owned(),
            color: Some(SpaceColor::Blue),
            query: None,
            kind: Some(SpaceKind::Regular),
        })
        .await
        .expect("reg_populated");
    let reg_empty = db
        .create_space(CreateSpaceInput {
            name: "Empty".to_owned(),
            color: Some(SpaceColor::Green),
            query: None,
            kind: Some(SpaceKind::Regular),
        })
        .await
        .expect("reg_empty");
    let smart = db
        .create_space(CreateSpaceInput {
            name: "Smart".to_owned(),
            color: Some(SpaceColor::Purple),
            query: None,
            kind: Some(SpaceKind::Smart),
        })
        .await
        .expect("smart");

    db.add_many_to_space(
        &reg_populated.id,
        &[n1.detail.id, n2.detail.id, archived.detail.id],
    )
    .await
    .expect("add");

    let spaces = db.list_spaces().await.expect("list_spaces");
    assert_eq!(spaces.len(), 3);
    assert_eq!(spaces[0].id, reg_populated.id);
    assert_eq!(spaces[0].item_count, Some(2));
    assert_eq!(spaces[1].id, reg_empty.id);
    assert_eq!(spaces[1].item_count, Some(0));
    assert_eq!(spaces[2].id, smart.id);
    assert_eq!(spaces[2].item_count, None);

    let updated = db
        .update_space(UpdateSpaceInput {
            id: reg_populated.id.clone(),
            name: Some("Populated Renamed".to_owned()),
            color: None,
            query: None,
            position: None,
        })
        .await
        .expect("update_space");
    assert_eq!(updated.item_count, Some(2));
}

#[tokio::test]
async fn batch_space_membership_preserves_order_clears_exclusions_and_is_idempotent() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let mut ids = Vec::new();
    for idx in 0..5 {
        let note = db
            .create_note(CreateNoteInput {
                title: Some(format!("N{idx}")),
                body: "b".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        ids.push(note.detail.id);
    }
    let regular = db
        .create_space(CreateSpaceInput {
            name: "BatchReg".to_owned(),
            color: None,
            query: None,
            kind: Some(SpaceKind::Regular),
        })
        .await
        .expect("reg");

    let added = db
        .add_many_to_space(
            &regular.id,
            &[
                ids[2].clone(),
                "missing".to_owned(),
                ids[0].clone(),
                ids[2].clone(),
                ids[4].clone(),
            ],
        )
        .await
        .expect("batch add");
    assert_eq!(added, vec![ids[2].clone(), ids[0].clone(), ids[4].clone()]);

    // Re-adding already-present items plus a new one only reports the new item.
    let second = db
        .add_many_to_space(&regular.id, &[ids[0].clone(), ids[1].clone()])
        .await
        .expect("second add");
    assert_eq!(second, vec![ids[1].clone()]);

    let removed = db
        .remove_many_from_space(
            &regular.id,
            &[
                ids[4].clone(),
                "missing".to_owned(),
                ids[0].clone(),
                ids[4].clone(),
            ],
        )
        .await
        .expect("batch remove");
    assert_eq!(removed, vec![ids[4].clone(), ids[0].clone()]);

    let spaces = db.list_spaces().await.expect("list");
    assert_eq!(spaces[0].item_count, Some(2));
}
