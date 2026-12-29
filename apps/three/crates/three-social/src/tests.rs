use three_core::{
    CaptureMode, DepthSource, HomeView, Moment, Provenance, RgbImage, TexturedMesh, Vec3,
};

use crate::journal::{decode_op, encode_op, Store};
use crate::*;

/// A tiny but genuine `.3` (a textured triangle pair), unique per `seed`.
fn capture(seed: u8, coverage: f32) -> Vec<u8> {
    let m = Moment {
        mesh: TexturedMesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [0.3, 0.0, 0.0],
                [0.0, 0.3, 0.0],
                [0.3, 0.3, 0.0],
                [0.0, 0.3, 0.0],
                [0.3, 0.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 6],
            uvs: vec![
                [0.1, 0.1],
                [0.4, 0.1],
                [0.1, 0.4],
                [0.6, 0.6],
                [0.5, 0.9],
                [0.9, 0.5],
            ],
            indices: (0..6).collect(),
            atlas: RgbImage::filled(16, 16, [seed, 90, 90]),
        },
        front_loop: None,
        provenance: Provenance {
            mode: CaptureMode::WalkAround,
            depth_source: DepthSource::Synthetic,
            frames_fused: 40,
            coverage,
            voxel_size: 0.005,
        },
        home: HomeView {
            target: Vec3::ZERO,
            distance: 1.0,
            yaw: 0.0,
            pitch: -0.1,
        },
        poster: RgbImage::filled(8, 8, [seed, 0, 0]),
        surroundings: None,
    };
    three_format::encode(&m).unwrap()
}

fn publish(s: &mut Social, author: UserId, caption: &str, at: u64) -> PostId {
    let (op, _) = Social::publish_op(author, caption, &capture(at as u8, 1.0), at).unwrap();
    match s.apply(&op).unwrap() {
        Applied::Post(p) => p,
        _ => unreachable!(),
    }
}

#[test]
fn handles_follow_the_rules_and_are_unique() {
    let mut s = Social::new();
    assert!(s.sign_up("Teja", "Teja", 1).is_ok(), "case folds to teja");
    assert_eq!(s.sign_up("teja", "Other", 2), Err(SocialError::HandleTaken));
    assert!(matches!(
        s.sign_up("ab", "x", 3),
        Err(SocialError::BadHandle(_))
    ));
    assert!(matches!(
        s.sign_up("has space", "x", 3),
        Err(SocialError::BadHandle(_))
    ));
    assert!(matches!(
        s.sign_up(".dot", "x", 3),
        Err(SocialError::BadHandle(_))
    ));
    assert!(s.sign_up("@maya.k_2", "Maya", 3).is_ok());
    assert_eq!(s.by_handle("@MAYA.K_2").unwrap().name, "Maya");
}

#[test]
fn only_real_3d_captures_can_be_posted() {
    let mut s = Social::new();
    let me = s.sign_up("teja", "Teja", 1).unwrap();
    // A JPEG renamed to .3, a truncated capture, a capture that covers too
    // little of the subject: all refused with a reason.
    let jpeg = b"\xff\xd8\xff\xe0\x00\x10JFIF".to_vec();
    assert!(matches!(
        Social::publish_op(me, "hi", &jpeg, 2),
        Err(SocialError::NotA3dCapture(_))
    ));
    let good = capture(1, 1.0);
    assert!(matches!(
        Social::publish_op(me, "hi", &good[..good.len() / 2], 2),
        Err(SocialError::NotA3dCapture(_))
    ));
    assert!(matches!(
        Social::publish_op(me, "hi", &capture(2, 0.3), 2),
        Err(SocialError::NotA3dCapture(_))
    ));
    let p = publish(&mut s, me, "first #3d post with @nobody", 5);
    let post = s.post(p).unwrap();
    assert!(post.synthetic, "test data stays labelled");
    assert_eq!(post.tags, vec!["3d"]);
}

#[test]
fn feed_explore_and_profiles() {
    let mut s = Social::new();
    let a = s.sign_up("ana", "Ana", 1).unwrap();
    let b = s.sign_up("ben", "Ben", 1).unwrap();
    let c = s.sign_up("cyd", "Cyd", 1).unwrap();
    let pa = publish(&mut s, a, "ana's", 10);
    let pb = publish(&mut s, b, "ben's", 20);
    let pc = publish(&mut s, c, "cy's", 30);
    s.apply(&Op::Follow {
        by: a,
        who: b,
        at: 40,
    })
    .unwrap();
    let feed: Vec<PostId> = s.feed(a, None, 10).iter().map(|v| v.post.id).collect();
    assert_eq!(feed, vec![pb, pa], "followed + own, newest first; not cy");
    // Paging.
    assert_eq!(
        s.feed(a, Some(pb), 10)
            .iter()
            .map(|v| v.post.id)
            .collect::<Vec<_>>(),
        vec![pa]
    );
    // Explore ranks engagement: likes lift ben's older post over cy's.
    s.apply(&Op::Like {
        by: c,
        post: pb,
        at: 41,
    })
    .unwrap();
    s.apply(&Op::Comment {
        by: c,
        post: pb,
        text: "wow".into(),
        at: 42,
    })
    .unwrap();
    let ex: Vec<PostId> = s.explore(a, 50, 10).iter().map(|v| v.post.id).collect();
    assert_eq!(ex, vec![pb, pc], "no own posts; engagement first");
    let prof = s.profile(a, b).unwrap();
    assert!(prof.you_follow && !prof.follows_you && prof.followers == 1 && prof.posts == 1);
    let view = s.post_view(c, pb).unwrap();
    assert!(view.liked && view.likes == 1 && view.comments == 1);
}

#[test]
fn likes_comments_and_notifications() {
    let mut s = Social::new();
    let a = s.sign_up("ana", "Ana", 1).unwrap();
    let b = s.sign_up("ben", "Ben", 1).unwrap();
    let p = publish(&mut s, a, "spin me", 10);
    s.apply(&Op::Like {
        by: b,
        post: p,
        at: 11,
    })
    .unwrap();
    s.apply(&Op::Like {
        by: b,
        post: p,
        at: 12,
    })
    .unwrap(); // idempotent
    assert_eq!(s.post_view(a, p).unwrap().likes, 1);
    assert_eq!(s.unread(a), 1, "one like, one notification");
    s.apply(&Op::Like {
        by: a,
        post: p,
        at: 13,
    })
    .unwrap();
    assert_eq!(s.unread(a), 1, "liking your own post notifies no one");
    let Applied::Comment(cid) = s
        .apply(&Op::Comment {
            by: b,
            post: p,
            text: "  great @ana  ".into(),
            at: 14,
        })
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(s.comments(a, p).unwrap()[0].0.text, "great @ana");
    assert_eq!(s.unread(a), 2);
    assert_eq!(
        s.apply(&Op::Comment {
            by: b,
            post: p,
            text: "   ".into(),
            at: 15
        }),
        Err(SocialError::Empty("comment"))
    );
    let long = "x".repeat(MAX_COMMENT + 1);
    assert!(matches!(
        s.apply(&Op::Comment {
            by: b,
            post: p,
            text: long,
            at: 15
        }),
        Err(SocialError::TooLong(..))
    ));
    // The post's author may delete someone else's comment; a stranger may not.
    let c = s.sign_up("cyd", "Cyd", 1).unwrap();
    assert!(matches!(
        s.apply(&Op::DeleteComment {
            by: c,
            comment: cid
        }),
        Err(SocialError::NotAllowed(_))
    ));
    s.apply(&Op::DeleteComment {
        by: a,
        comment: cid,
    })
    .unwrap();
    assert_eq!(s.unread(a), 1, "the comment's notification went with it");
    s.apply(&Op::Unlike { by: b, post: p }).unwrap();
    assert_eq!(s.unread(a), 0);
    s.apply(&Op::MarkRead { user: a }).unwrap();
}

#[test]
fn private_accounts_take_requests() {
    let mut s = Social::new();
    let a = s.sign_up("ana", "Ana", 1).unwrap();
    let b = s.sign_up("ben", "Ben", 1).unwrap();
    s.apply(&Op::EditProfile {
        user: a,
        name: "Ana".into(),
        bio: "3D only".into(),
        private: true,
    })
    .unwrap();
    let p = publish(&mut s, a, "for friends", 10);
    assert!(s.post_view(b, p).is_err(), "hidden from strangers");
    assert!(!s.profile(b, a).unwrap().visible);
    assert_eq!(
        s.apply(&Op::Follow {
            by: b,
            who: a,
            at: 11
        })
        .unwrap(),
        Applied::Requested
    );
    assert!(s.profile(b, a).unwrap().requested);
    assert_eq!(s.follow_requests(a).len(), 1);
    s.apply(&Op::Approve {
        owner: a,
        requester: b,
        at: 12,
    })
    .unwrap();
    assert!(s.post_view(b, p).is_ok(), "approved followers see it");
    assert!(
        s.explore(b, 20, 10).is_empty(),
        "private posts never reach explore"
    );
}

#[test]
fn blocking_severs_everything_both_ways() {
    let mut s = Social::new();
    let a = s.sign_up("ana", "Ana", 1).unwrap();
    let b = s.sign_up("ben", "Ben", 1).unwrap();
    let p = publish(&mut s, a, "x", 10);
    s.apply(&Op::Follow {
        by: b,
        who: a,
        at: 11,
    })
    .unwrap();
    s.apply(&Op::Follow {
        by: a,
        who: b,
        at: 11,
    })
    .unwrap();
    s.apply(&Op::Block { by: a, who: b }).unwrap();
    assert_eq!(s.profile(a, b).unwrap_err(), SocialError::NoSuchUser);
    assert!(s.post_view(b, p).is_err());
    assert_eq!(
        s.apply(&Op::Follow {
            by: b,
            who: a,
            at: 12
        }),
        Err(SocialError::Blocked)
    );
    assert!(s.search(b, "an").is_empty());
    assert_eq!(
        s.profile(a, a).unwrap().followers,
        0,
        "the follows are gone"
    );
}

#[test]
fn only_authors_delete_posts_and_deletion_cleans_up() {
    let mut s = Social::new();
    let a = s.sign_up("ana", "Ana", 1).unwrap();
    let b = s.sign_up("ben", "Ben", 1).unwrap();
    let p = publish(&mut s, a, "x", 10);
    s.apply(&Op::Like {
        by: b,
        post: p,
        at: 11,
    })
    .unwrap();
    s.apply(&Op::Save { by: b, post: p }).unwrap();
    assert!(matches!(
        s.apply(&Op::DeletePost { by: b, post: p }),
        Err(SocialError::NotAllowed(_))
    ));
    s.apply(&Op::DeletePost { by: a, post: p }).unwrap();
    assert!(s.saved(b).is_empty() && s.notifications(a).is_empty());
}

#[test]
fn search_and_tags() {
    let mut s = Social::new();
    let a = s.sign_up("maya_k", "Maya Kapoor", 1).unwrap();
    s.sign_up("kai", "Kai Lee", 1).unwrap();
    assert_eq!(s.search(a, "kap").len(), 1, "by a word of the name");
    assert_eq!(
        s.search(a, "@ka").len(),
        2,
        "kai by handle, Maya by her surname Kapoor"
    );
    publish(&mut s, a, "sunset in #Goa, #3D!", 5);
    assert_eq!(s.tagged(a, "#goa").len(), 1);
    assert_eq!(
        parse_tags("hi @Ana. #one,#two #one"),
        (
            vec!["one".to_string(), "two".to_string()],
            vec!["ana".to_string()]
        )
    );
}

#[test]
fn every_op_survives_the_journal_line_format() {
    let ops = vec![
        Op::SignUp {
            handle: "a\tb".into(),
            name: "Line\nbreak \\ slash".into(),
            at: 9,
        },
        Op::EditProfile {
            user: UserId(1),
            name: "N".into(),
            bio: "b".into(),
            private: true,
        },
        Op::Publish {
            author: UserId(1),
            caption: "cap\twith tab".into(),
            media: MediaId("ab".repeat(32)),
            mode: CaptureMode::TurnInPlace,
            synthetic: true,
            at: 3,
        },
        Op::Comment {
            by: UserId(2),
            post: PostId(3),
            text: "c".into(),
            at: 4,
        },
        Op::Report {
            by: UserId(2),
            post: PostId(3),
            reason: "spam".into(),
        },
        Op::MarkRead { user: UserId(1) },
    ];
    for op in ops {
        assert_eq!(decode_op(&encode_op(&op)).unwrap(), op);
    }
    assert!(decode_op("publish\t1\tx\tnot-a-hash\twalk-around\t0\t1").is_err());
}

#[test]
fn the_store_persists_and_replays() {
    let dir = std::env::temp_dir().join(format!("three-social-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (a, p) = {
        let mut st = Store::open(&dir).unwrap();
        let Applied::User(a) = st
            .apply(Op::SignUp {
                handle: "ana".into(),
                name: "Ana".into(),
                at: 1,
            })
            .unwrap()
        else {
            panic!()
        };
        let Applied::User(b) = st
            .apply(Op::SignUp {
                handle: "ben".into(),
                name: "Ben".into(),
                at: 1,
            })
            .unwrap()
        else {
            panic!()
        };
        let p = st.publish(a, "kept", &capture(7, 1.0), 2).unwrap();
        st.apply(Op::Like {
            by: b,
            post: p,
            at: 3,
        })
        .unwrap();
        // A refused op is not journalled.
        assert!(st
            .apply(Op::SignUp {
                handle: "ana".into(),
                name: "Again".into(),
                at: 4
            })
            .is_err());
        (a, p)
    };
    // Simulate a torn final write.
    {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(dir.join("journal"))
            .unwrap();
        use std::io::Write;
        f.write_all(b"comment\t2\t1\thalf").unwrap();
    }
    let st = Store::open(&dir).unwrap();
    let v = st.social.post_view(a, p).unwrap();
    assert_eq!(v.likes, 1);
    assert_eq!(v.comments, 0, "the torn comment is dropped");
    let bytes = st.media(&v.post.media).unwrap();
    assert!(
        verify_capture(&bytes).is_ok(),
        "the capture is stored intact"
    );
    // Reopening after the repair works again, and appends cleanly.
    drop(st);
    let mut st = Store::open(&dir).unwrap();
    st.apply(Op::MarkRead { user: a }).unwrap();
    drop(st);
    assert!(Store::open(&dir).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_journal_is_not_readable_on_the_disk_and_an_old_one_is_sealed() {
    let dir = std::env::temp_dir().join(format!("three-social-sealed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A journal written before anything was sealed.
    let old = encode_op(&Op::SignUp {
        handle: "ana".into(),
        name: "Ana Plain".into(),
        at: 1,
    });
    std::fs::write(dir.join("journal"), format!("{old}\n")).unwrap();

    let mut st = Store::open(&dir).unwrap();
    assert!(st.social.by_handle("ana").is_some(), "the old journal still replays");
    st.apply(Op::SignUp {
        handle: "ben".into(),
        name: "Ben Hidden".into(),
        at: 2,
    })
    .unwrap();
    drop(st);

    let on_disk = std::fs::read_to_string(dir.join("journal")).unwrap();
    // Words base64 cannot spell by chance: each has a space or a tab.
    for word in ["Ana Plain", "Ben Hidden", "\tana", "\tben"] {
        assert!(!on_disk.contains(word), "{word:?} is readable in the journal");
    }
    assert_eq!(on_disk.lines().count(), 2);

    let st = Store::open(&dir).unwrap();
    assert!(st.social.by_handle("ana").is_some() && st.social.by_handle("ben").is_some());
    drop(st);

    // Without the key the journal is refused, not replayed as something else.
    std::fs::remove_file(dir.join("sealed.key")).unwrap();
    assert!(Store::open(&dir).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
