//! `three-social` — the people side of `3`: accounts, posts, likes,
//! comments, follows, feeds, notifications. No UI, no network: the rules,
//! and a durable local store ([`journal`]) the app and a server can share.
//!
//! **Every post is a real 3D capture.** [`Social::publish`] accepts only a
//! `.3` file that decodes — a model made by the app's guided capture. A
//! photo, a video, a renamed file: rejected, with a reason to show.
//!
//! Time is passed in (`now`, Unix seconds), so everything here is
//! deterministic and testable.

pub mod journal;
pub mod sha256;

use std::collections::{BTreeMap, HashMap, HashSet};

use three_core::{CaptureMode, DepthSource, Moment};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PostId(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommentId(pub u64);

/// A post's media, by content: the SHA-256 of its `.3` bytes, hex.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MediaId(pub String);

pub const MAX_CAPTION: usize = 2200;
pub const MAX_COMMENT: usize = 500;
pub const MAX_BIO: usize = 150;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: UserId,
    pub handle: String,
    pub name: String,
    pub bio: String,
    pub private: bool,
    pub created: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Post {
    pub id: PostId,
    pub author: UserId,
    pub caption: String,
    pub created: u64,
    pub media: MediaId,
    pub mode: CaptureMode,
    /// The model is the synthetic test subject (labelled in the app).
    pub synthetic: bool,
    pub tags: Vec<String>,
    pub mentions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: CommentId,
    pub post: PostId,
    pub author: UserId,
    pub text: String,
    pub created: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Liked {
        by: UserId,
        post: PostId,
    },
    Commented {
        by: UserId,
        post: PostId,
        comment: CommentId,
    },
    Followed {
        by: UserId,
    },
    FollowRequest {
        by: UserId,
    },
    RequestApproved {
        by: UserId,
    },
    Mentioned {
        by: UserId,
        post: PostId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub to: UserId,
    pub notice: Notice,
    pub at: u64,
    pub read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialError {
    BadHandle(&'static str),
    HandleTaken,
    NoSuchUser,
    NoSuchPost,
    NoSuchComment,
    Empty(&'static str),
    TooLong(&'static str, usize),
    /// The media is not a 3D capture from the app.
    NotA3dCapture(String),
    NotAllowed(&'static str),
    Blocked,
}

impl std::fmt::Display for SocialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SocialError::BadHandle(why) => write!(f, "that handle won't work: {why}"),
            SocialError::HandleTaken => write!(f, "that handle is taken"),
            SocialError::NoSuchUser => write!(f, "no such account"),
            SocialError::NoSuchPost => write!(f, "that post is gone"),
            SocialError::NoSuchComment => write!(f, "that comment is gone"),
            SocialError::Empty(what) => write!(f, "the {what} is empty"),
            SocialError::TooLong(what, max) => {
                write!(f, "the {what} is longer than {max} characters")
            }
            SocialError::NotA3dCapture(why) => {
                write!(f, "posts on 3 are 3D captures made in the app ({why})")
            }
            SocialError::NotAllowed(why) => write!(f, "{why}"),
            SocialError::Blocked => write!(f, "you can't interact with this account"),
        }
    }
}

impl std::error::Error for SocialError {}

/// A post as one viewer sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct PostView {
    pub post: Post,
    pub author: User,
    pub likes: usize,
    pub comments: usize,
    pub liked: bool,
    pub saved: bool,
}

/// A profile as one viewer sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileView {
    pub user: User,
    pub posts: usize,
    pub followers: usize,
    pub following: usize,
    pub you_follow: bool,
    pub requested: bool,
    pub follows_you: bool,
    /// False for a private account the viewer does not follow: the grid is
    /// hidden, the counts are not.
    pub visible: bool,
}

/// One change to the social graph. The journal stores these; replaying
/// them rebuilds the state exactly.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    SignUp {
        handle: String,
        name: String,
        at: u64,
    },
    EditProfile {
        user: UserId,
        name: String,
        bio: String,
        private: bool,
    },
    Publish {
        author: UserId,
        caption: String,
        media: MediaId,
        mode: CaptureMode,
        synthetic: bool,
        at: u64,
    },
    DeletePost {
        by: UserId,
        post: PostId,
    },
    Like {
        by: UserId,
        post: PostId,
        at: u64,
    },
    Unlike {
        by: UserId,
        post: PostId,
    },
    Save {
        by: UserId,
        post: PostId,
    },
    Unsave {
        by: UserId,
        post: PostId,
    },
    Comment {
        by: UserId,
        post: PostId,
        text: String,
        at: u64,
    },
    DeleteComment {
        by: UserId,
        comment: CommentId,
    },
    Follow {
        by: UserId,
        who: UserId,
        at: u64,
    },
    Unfollow {
        by: UserId,
        who: UserId,
    },
    Approve {
        owner: UserId,
        requester: UserId,
        at: u64,
    },
    Decline {
        owner: UserId,
        requester: UserId,
    },
    Block {
        by: UserId,
        who: UserId,
    },
    Unblock {
        by: UserId,
        who: UserId,
    },
    Report {
        by: UserId,
        post: PostId,
        reason: String,
    },
    MarkRead {
        user: UserId,
    },
}

#[derive(Debug, Default, Clone)]
pub struct Social {
    users: BTreeMap<UserId, User>,
    handles: HashMap<String, UserId>,
    posts: BTreeMap<PostId, Post>,
    comments: BTreeMap<CommentId, Comment>,
    likes: HashMap<PostId, HashSet<UserId>>,
    saves: HashSet<(UserId, PostId)>,
    /// (follower, followee)
    follows: HashSet<(UserId, UserId)>,
    /// (requester, owner)
    requests: HashSet<(UserId, UserId)>,
    /// (blocker, blocked)
    blocks: HashSet<(UserId, UserId)>,
    reports: Vec<(UserId, PostId, String)>,
    notifications: Vec<Notification>,
    next_user: u64,
    next_post: u64,
    next_comment: u64,
}

/// Lowercase `#tags` and `@mentions` in a caption.
pub fn parse_tags(text: &str) -> (Vec<String>, Vec<String>) {
    let mut tags = Vec::new();
    let mut mentions = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == ',' || c == '!' || c == '?') {
        let w = word.trim_end_matches(['.', ':', ';', ')']);
        let body = |s: &str| {
            s.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                && !s.is_empty()
        };
        if let Some(t) = w.strip_prefix('#') {
            if body(t) && !tags.contains(&t.to_lowercase()) {
                tags.push(t.to_lowercase());
            }
        } else if let Some(m) = w.strip_prefix('@') {
            if body(m) && !mentions.contains(&m.to_lowercase()) {
                mentions.push(m.to_lowercase());
            }
        }
    }
    (tags, mentions)
}

/// Handle rules: 3–30 of a–z, 0–9, `_` and `.`; not starting or ending
/// with `.`, no `..`.
pub fn check_handle(h: &str) -> Result<String, SocialError> {
    let h = h.trim().trim_start_matches('@').to_lowercase();
    if h.len() < 3 {
        return Err(SocialError::BadHandle("at least 3 characters"));
    }
    if h.len() > 30 {
        return Err(SocialError::BadHandle("at most 30 characters"));
    }
    if !h
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
    {
        return Err(SocialError::BadHandle("letters, numbers, _ and . only"));
    }
    if h.starts_with('.') || h.ends_with('.') || h.contains("..") {
        return Err(SocialError::BadHandle("dots only between characters"));
    }
    Ok(h)
}

/// Check that media bytes are a real 3D capture; return what a post needs.
pub fn verify_capture(bytes: &[u8]) -> Result<(MediaId, Moment), SocialError> {
    let m = three_format::decode(bytes).map_err(|e| SocialError::NotA3dCapture(e.to_string()))?;
    if m.provenance.coverage < 0.5 {
        return Err(SocialError::NotA3dCapture(
            "it covers less than half the way round".into(),
        ));
    }
    Ok((MediaId(sha256::hex(&sha256::sha256(bytes))), m))
}

impl Social {
    pub fn new() -> Social {
        Social::default()
    }

    // ---------------------------------------------------------------- reads

    pub fn user(&self, id: UserId) -> Option<&User> {
        self.users.get(&id)
    }

    pub fn by_handle(&self, handle: &str) -> Option<&User> {
        self.handles
            .get(&handle.trim_start_matches('@').to_lowercase())
            .and_then(|id| self.users.get(id))
    }

    pub fn post(&self, id: PostId) -> Option<&Post> {
        self.posts.get(&id)
    }

    fn blocked_between(&self, a: UserId, b: UserId) -> bool {
        self.blocks.contains(&(a, b)) || self.blocks.contains(&(b, a))
    }

    fn follows(&self, a: UserId, b: UserId) -> bool {
        self.follows.contains(&(a, b))
    }

    /// May `viewer` see `post`?
    pub fn can_see(&self, viewer: UserId, post: &Post) -> bool {
        if self.blocked_between(viewer, post.author) {
            return false;
        }
        let Some(author) = self.users.get(&post.author) else {
            return false;
        };
        !author.private || viewer == post.author || self.follows(viewer, post.author)
    }

    fn view(&self, viewer: UserId, p: &Post) -> PostView {
        PostView {
            post: p.clone(),
            author: self.users[&p.author].clone(),
            likes: self.likes.get(&p.id).map_or(0, HashSet::len),
            comments: self.comments.values().filter(|c| c.post == p.id).count(),
            liked: self.likes.get(&p.id).is_some_and(|l| l.contains(&viewer)),
            saved: self.saves.contains(&(viewer, p.id)),
        }
    }

    pub fn post_view(&self, viewer: UserId, id: PostId) -> Result<PostView, SocialError> {
        let p = self.posts.get(&id).ok_or(SocialError::NoSuchPost)?;
        if !self.can_see(viewer, p) {
            return Err(SocialError::NoSuchPost);
        }
        Ok(self.view(viewer, p))
    }

    /// Home: posts from people `viewer` follows, and their own, newest
    /// first. `before` pages backwards.
    pub fn feed(&self, viewer: UserId, before: Option<PostId>, limit: usize) -> Vec<PostView> {
        self.posts
            .values()
            .rev()
            .filter(|p| before.is_none_or(|b| p.id < b))
            .filter(|p| p.author == viewer || self.follows(viewer, p.author))
            .filter(|p| self.can_see(viewer, p))
            .take(limit)
            .map(|p| self.view(viewer, p))
            .collect()
    }

    /// Explore: public posts from anyone, ranked by engagement that fades
    /// with age (half-life two days).
    pub fn explore(&self, viewer: UserId, now: u64, limit: usize) -> Vec<PostView> {
        let mut scored: Vec<(f64, &Post)> = self
            .posts
            .values()
            .filter(|p| p.author != viewer && self.can_see(viewer, p))
            .filter(|p| !self.users[&p.author].private)
            .map(|p| {
                let likes = self.likes.get(&p.id).map_or(0, HashSet::len) as f64;
                let comments = self.comments.values().filter(|c| c.post == p.id).count() as f64;
                let age_days = now.saturating_sub(p.created) as f64 / 86_400.0;
                (
                    (1.0 + likes + 2.0 * comments) * 0.5f64.powf(age_days / 2.0),
                    p,
                )
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.id.cmp(&a.1.id)));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, p)| self.view(viewer, p))
            .collect()
    }

    pub fn profile(&self, viewer: UserId, user: UserId) -> Result<ProfileView, SocialError> {
        let u = self.users.get(&user).ok_or(SocialError::NoSuchUser)?;
        if self.blocked_between(viewer, user) {
            return Err(SocialError::NoSuchUser);
        }
        Ok(ProfileView {
            user: u.clone(),
            posts: self.posts.values().filter(|p| p.author == user).count(),
            followers: self.follows.iter().filter(|(_, b)| *b == user).count(),
            following: self.follows.iter().filter(|(a, _)| *a == user).count(),
            you_follow: self.follows(viewer, user),
            requested: self.requests.contains(&(viewer, user)),
            follows_you: self.follows(user, viewer),
            visible: !u.private || viewer == user || self.follows(viewer, user),
        })
    }

    /// A profile's grid, newest first (empty if hidden from `viewer`).
    pub fn posts_by(&self, viewer: UserId, user: UserId) -> Vec<PostView> {
        self.posts
            .values()
            .rev()
            .filter(|p| p.author == user && self.can_see(viewer, p))
            .map(|p| self.view(viewer, p))
            .collect()
    }

    pub fn saved(&self, viewer: UserId) -> Vec<PostView> {
        self.posts
            .values()
            .rev()
            .filter(|p| self.saves.contains(&(viewer, p.id)) && self.can_see(viewer, p))
            .map(|p| self.view(viewer, p))
            .collect()
    }

    pub fn comments(
        &self,
        viewer: UserId,
        post: PostId,
    ) -> Result<Vec<(Comment, User)>, SocialError> {
        let p = self.posts.get(&post).ok_or(SocialError::NoSuchPost)?;
        if !self.can_see(viewer, p) {
            return Err(SocialError::NoSuchPost);
        }
        Ok(self
            .comments
            .values()
            .filter(|c| c.post == post && !self.blocked_between(viewer, c.author))
            .map(|c| (c.clone(), self.users[&c.author].clone()))
            .collect())
    }

    pub fn tagged(&self, viewer: UserId, tag: &str) -> Vec<PostView> {
        let t = tag.trim_start_matches('#').to_lowercase();
        self.posts
            .values()
            .rev()
            .filter(|p| p.tags.contains(&t) && self.can_see(viewer, p))
            .map(|p| self.view(viewer, p))
            .collect()
    }

    /// Accounts whose handle or name starts with (any word of) `q`.
    pub fn search(&self, viewer: UserId, q: &str) -> Vec<User> {
        let q = q.trim().trim_start_matches('@').to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        self.users
            .values()
            .filter(|u| !self.blocked_between(viewer, u.id))
            .filter(|u| {
                u.handle.starts_with(&q)
                    || u.name
                        .to_lowercase()
                        .split_whitespace()
                        .any(|w| w.starts_with(&q))
            })
            .take(30)
            .cloned()
            .collect()
    }

    pub fn notifications(&self, user: UserId) -> Vec<Notification> {
        self.notifications
            .iter()
            .rev()
            .filter(|n| n.to == user)
            .cloned()
            .collect()
    }

    pub fn unread(&self, user: UserId) -> usize {
        self.notifications
            .iter()
            .filter(|n| n.to == user && !n.read)
            .count()
    }

    pub fn follow_requests(&self, owner: UserId) -> Vec<User> {
        self.requests
            .iter()
            .filter(|(_, o)| *o == owner)
            .filter_map(|(r, _)| self.users.get(r).cloned())
            .collect()
    }

    pub fn reports(&self) -> &[(UserId, PostId, String)] {
        &self.reports
    }

    // --------------------------------------------------------------- writes

    /// Check an operation and apply it. Every write goes through here, so
    /// the journal replays exactly what was accepted.
    pub fn apply(&mut self, op: &Op) -> Result<Applied, SocialError> {
        match op {
            Op::SignUp { handle, name, at } => {
                let h = check_handle(handle)?;
                if self.handles.contains_key(&h) {
                    return Err(SocialError::HandleTaken);
                }
                let name = name.trim();
                if name.is_empty() {
                    return Err(SocialError::Empty("name"));
                }
                self.next_user += 1;
                let id = UserId(self.next_user);
                self.users.insert(
                    id,
                    User {
                        id,
                        handle: h.clone(),
                        name: name.to_string(),
                        bio: String::new(),
                        private: false,
                        created: *at,
                    },
                );
                self.handles.insert(h, id);
                Ok(Applied::User(id))
            }
            Op::EditProfile {
                user,
                name,
                bio,
                private,
            } => {
                if bio.chars().count() > MAX_BIO {
                    return Err(SocialError::TooLong("bio", MAX_BIO));
                }
                if name.trim().is_empty() {
                    return Err(SocialError::Empty("name"));
                }
                let was_private;
                {
                    let u = self.users.get_mut(user).ok_or(SocialError::NoSuchUser)?;
                    was_private = u.private;
                    u.name = name.trim().to_string();
                    u.bio = bio.trim().to_string();
                    u.private = *private;
                }
                // Going public lets pending requests in.
                if was_private && !*private {
                    let pending: Vec<UserId> = self
                        .requests
                        .iter()
                        .filter(|(_, o)| o == user)
                        .map(|(r, _)| *r)
                        .collect();
                    for r in pending {
                        self.requests.remove(&(r, *user));
                        self.follows.insert((r, *user));
                    }
                }
                Ok(Applied::Done)
            }
            Op::Publish {
                author,
                caption,
                media,
                mode,
                synthetic,
                at,
            } => {
                self.users.get(author).ok_or(SocialError::NoSuchUser)?;
                if caption.chars().count() > MAX_CAPTION {
                    return Err(SocialError::TooLong("caption", MAX_CAPTION));
                }
                self.next_post += 1;
                let id = PostId(self.next_post);
                let (tags, mentions) = parse_tags(caption);
                for m in &mentions {
                    if let Some(&who) = self.handles.get(m) {
                        if who != *author && !self.blocked_between(who, *author) {
                            self.notify(
                                who,
                                Notice::Mentioned {
                                    by: *author,
                                    post: id,
                                },
                                *at,
                            );
                        }
                    }
                }
                self.posts.insert(
                    id,
                    Post {
                        id,
                        author: *author,
                        caption: caption.trim().to_string(),
                        created: *at,
                        media: media.clone(),
                        mode: *mode,
                        synthetic: *synthetic,
                        tags,
                        mentions,
                    },
                );
                Ok(Applied::Post(id))
            }
            Op::DeletePost { by, post } => {
                let p = self.posts.get(post).ok_or(SocialError::NoSuchPost)?;
                if p.author != *by {
                    return Err(SocialError::NotAllowed("only the author can delete a post"));
                }
                self.posts.remove(post);
                self.likes.remove(post);
                self.saves.retain(|(_, p)| p != post);
                self.comments.retain(|_, c| c.post != *post);
                self.notifications
                    .retain(|n| !notice_post(&n.notice).is_some_and(|p| p == *post));
                Ok(Applied::Done)
            }
            Op::Like { by, post, at } => {
                let p = self.posts.get(post).ok_or(SocialError::NoSuchPost)?.clone();
                if !self.can_see(*by, &p) {
                    return Err(SocialError::NoSuchPost);
                }
                if self.likes.entry(*post).or_default().insert(*by) && p.author != *by {
                    self.notify(
                        p.author,
                        Notice::Liked {
                            by: *by,
                            post: *post,
                        },
                        *at,
                    );
                }
                Ok(Applied::Done)
            }
            Op::Unlike { by, post } => {
                if let Some(l) = self.likes.get_mut(post) {
                    l.remove(by);
                }
                self.notifications.retain(|n| {
                    n.notice
                        != Notice::Liked {
                            by: *by,
                            post: *post,
                        }
                });
                Ok(Applied::Done)
            }
            Op::Save { by, post } => {
                let p = self.posts.get(post).ok_or(SocialError::NoSuchPost)?;
                if !self.can_see(*by, p) {
                    return Err(SocialError::NoSuchPost);
                }
                self.saves.insert((*by, *post));
                Ok(Applied::Done)
            }
            Op::Unsave { by, post } => {
                self.saves.remove(&(*by, *post));
                Ok(Applied::Done)
            }
            Op::Comment { by, post, text, at } => {
                let p = self.posts.get(post).ok_or(SocialError::NoSuchPost)?.clone();
                if !self.can_see(*by, &p) {
                    return Err(SocialError::NoSuchPost);
                }
                let text = text.trim();
                if text.is_empty() {
                    return Err(SocialError::Empty("comment"));
                }
                if text.chars().count() > MAX_COMMENT {
                    return Err(SocialError::TooLong("comment", MAX_COMMENT));
                }
                self.next_comment += 1;
                let id = CommentId(self.next_comment);
                self.comments.insert(
                    id,
                    Comment {
                        id,
                        post: *post,
                        author: *by,
                        text: text.to_string(),
                        created: *at,
                    },
                );
                if p.author != *by {
                    self.notify(
                        p.author,
                        Notice::Commented {
                            by: *by,
                            post: *post,
                            comment: id,
                        },
                        *at,
                    );
                }
                for m in parse_tags(text).1 {
                    if let Some(&who) = self.handles.get(&m) {
                        if who != *by && who != p.author && self.can_see(who, &p) {
                            self.notify(
                                who,
                                Notice::Mentioned {
                                    by: *by,
                                    post: *post,
                                },
                                *at,
                            );
                        }
                    }
                }
                Ok(Applied::Comment(id))
            }
            Op::DeleteComment { by, comment } => {
                let c = self
                    .comments
                    .get(comment)
                    .ok_or(SocialError::NoSuchComment)?;
                let post_author = self.posts.get(&c.post).map(|p| p.author);
                if c.author != *by && post_author != Some(*by) {
                    return Err(SocialError::NotAllowed(
                        "only its author or the post's author can delete a comment",
                    ));
                }
                let id = *comment;
                self.comments.remove(comment);
                self.notifications.retain(
                    |n| !matches!(n.notice, Notice::Commented { comment, .. } if comment == id),
                );
                Ok(Applied::Done)
            }
            Op::Follow { by, who, at } => {
                if by == who {
                    return Err(SocialError::NotAllowed("you can't follow yourself"));
                }
                let target = self.users.get(who).ok_or(SocialError::NoSuchUser)?;
                if self.blocked_between(*by, *who) {
                    return Err(SocialError::Blocked);
                }
                if self.follows(*by, *who) {
                    return Ok(Applied::Done);
                }
                if target.private {
                    if self.requests.insert((*by, *who)) {
                        self.notify(*who, Notice::FollowRequest { by: *by }, *at);
                    }
                    return Ok(Applied::Requested);
                }
                self.follows.insert((*by, *who));
                self.notify(*who, Notice::Followed { by: *by }, *at);
                Ok(Applied::Done)
            }
            Op::Unfollow { by, who } => {
                self.follows.remove(&(*by, *who));
                self.requests.remove(&(*by, *who));
                Ok(Applied::Done)
            }
            Op::Approve {
                owner,
                requester,
                at,
            } => {
                if !self.requests.remove(&(*requester, *owner)) {
                    return Err(SocialError::NotAllowed("there is no such request"));
                }
                self.follows.insert((*requester, *owner));
                self.notify(*requester, Notice::RequestApproved { by: *owner }, *at);
                Ok(Applied::Done)
            }
            Op::Decline { owner, requester } => {
                self.requests.remove(&(*requester, *owner));
                Ok(Applied::Done)
            }
            Op::Block { by, who } => {
                if by == who {
                    return Err(SocialError::NotAllowed("you can't block yourself"));
                }
                self.users.get(who).ok_or(SocialError::NoSuchUser)?;
                self.blocks.insert((*by, *who));
                // Blocking severs everything between the two.
                for (a, b) in [(*by, *who), (*who, *by)] {
                    self.follows.remove(&(a, b));
                    self.requests.remove(&(a, b));
                }
                Ok(Applied::Done)
            }
            Op::Unblock { by, who } => {
                self.blocks.remove(&(*by, *who));
                Ok(Applied::Done)
            }
            Op::Report { by, post, reason } => {
                self.posts.get(post).ok_or(SocialError::NoSuchPost)?;
                if reason.trim().is_empty() {
                    return Err(SocialError::Empty("reason"));
                }
                self.reports.push((*by, *post, reason.trim().to_string()));
                Ok(Applied::Done)
            }
            Op::MarkRead { user } => {
                for n in &mut self.notifications {
                    if n.to == *user {
                        n.read = true;
                    }
                }
                Ok(Applied::Done)
            }
        }
    }

    fn notify(&mut self, to: UserId, notice: Notice, at: u64) {
        if !self
            .notifications
            .iter()
            .any(|n| n.to == to && n.notice == notice)
        {
            self.notifications.push(Notification {
                to,
                notice,
                at,
                read: false,
            });
        }
    }

    // ------------------------------------------------------- convenience

    pub fn sign_up(&mut self, handle: &str, name: &str, at: u64) -> Result<UserId, SocialError> {
        match self.apply(&Op::SignUp {
            handle: handle.into(),
            name: name.into(),
            at,
        })? {
            Applied::User(id) => Ok(id),
            _ => unreachable!("sign-up makes a user"),
        }
    }

    /// The publish op for `bytes`, after checking they are a real capture.
    pub fn publish_op(
        author: UserId,
        caption: &str,
        bytes: &[u8],
        at: u64,
    ) -> Result<(Op, Moment), SocialError> {
        let (media, m) = verify_capture(bytes)?;
        Ok((
            Op::Publish {
                author,
                caption: caption.into(),
                media,
                mode: m.provenance.mode,
                synthetic: m.provenance.depth_source == DepthSource::Synthetic,
                at,
            },
            m,
        ))
    }
}

fn notice_post(n: &Notice) -> Option<PostId> {
    match n {
        Notice::Liked { post, .. }
        | Notice::Commented { post, .. }
        | Notice::Mentioned { post, .. } => Some(*post),
        _ => None,
    }
}

/// What an accepted op created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Done,
    User(UserId),
    Post(PostId),
    Comment(CommentId),
    /// A follow of a private account became a request.
    Requested,
}

#[cfg(test)]
mod tests;
