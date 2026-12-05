//! Playback of YouTube videos through YouTube's own official embedded player.
//!
//! Luxify never downloads or extracts audio from YouTube. When a track comes
//! from a YouTube link, the official IFrame player (youtube.com's own player,
//! with its ads and controls intact) is shown inside Luxify and driven through
//! the public IFrame Player API. That keeps YouTube's terms satisfied: the
//! player stays visible and is not modified.
//!
//! The real implementation needs WebKitGTK and is compiled only with the
//! `youtube-player` cargo feature. Without it, `available()` is false.

/// Something the player reports back to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum WebEvent {
    Ended,
    Error(String),
}

/// Snapshot of the player, parsed from the page title the player page writes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WebState {
    /// YouTube IFrame state: -1 unstarted, 0 ended, 1 playing, 2 paused, 3 buffering, 5 cued.
    pub state: i32,
    pub pos: f64,
    pub dur: f64,
}

/// Parses `S|state|pos|dur` (state report) or `E|code` (error report).
pub fn parse_title(t: &str) -> Option<Result<WebState, String>> {
    let mut it = t.split('|');
    match it.next()? {
        "S" => {
            let state = it.next()?.parse().ok()?;
            let pos = it.next()?.parse().ok()?;
            let dur = it.next()?.parse().ok()?;
            Some(Ok(WebState { state, pos, dur }))
        }
        "E" => Some(Err(error_text(it.next().unwrap_or("")))),
        _ => None,
    }
}

fn error_text(code: &str) -> String {
    match code {
        "2" => "invalid video id".into(),
        "5" => "the HTML5 player failed".into(),
        "100" => "the video was removed or is private".into(),
        "101" | "150" => "the owner does not allow embedded playback".into(),
        "153" => "YouTube refused the embed (missing referrer)".into(),
        c => format!("YouTube player error {c}"),
    }
}

/// Extracts the 11-character video id from a YouTube link.
pub fn video_id(link: &str) -> Option<String> {
    let ok = |s: &str| s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let l = link.trim();
    if let Some(rest) = l.strip_prefix("yt:") {
        return ok(rest).then(|| rest.to_string());
    }
    if let Some((_, q)) = l.split_once('?') {
        for pair in q.split('&') {
            if let Some(("v", v)) = pair.split_once('=') {
                return ok(v).then(|| v.to_string());
            }
        }
    }
    if let Some(i) = l.find("youtu.be/") {
        let v: String = l[i + 9..].chars().take(11).collect();
        return ok(&v).then_some(v);
    }
    None
}

#[cfg(feature = "youtube-player")]
mod imp {
    use super::*;
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use webkit6::prelude::*;

    const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<style>html,body{margin:0;height:100%;background:#000;overflow:hidden}#p{width:100%;height:100%}</style></head>
<body><div id="p"></div>
<script src="https://www.youtube.com/iframe_api"></script>
<script>
var pl=null,ready=false,pend=null,vol=100,muted=false;
function onYouTubeIframeAPIReady(){
  pl=new YT.Player('p',{width:'100%',height:'100%',
    playerVars:{playsinline:1,rel:0,origin:location.origin},
    events:{onReady:function(){ready=true;pl.setVolume(vol);if(muted)pl.mute();if(pend){pl.loadVideoById(pend);pend=null;}rep();},
            onStateChange:rep,
            onError:function(e){document.title='E|'+e.data+'|'+Date.now();}}});
}
function rep(){
  if(!ready)return;
  var s=pl.getPlayerState(),p=pl.getCurrentTime()||0,d=pl.getDuration()||0;
  document.title='S|'+s+'|'+p.toFixed(1)+'|'+d.toFixed(1);
}
setInterval(rep,250);
function lxLoad(id){if(ready){pl.loadVideoById(id);}else{pend=id;}}
function lxPause(){if(ready)pl.pauseVideo();}
function lxPlay(){if(ready)pl.playVideo();}
function lxStop(){pend=null;if(ready)pl.stopVideo();}
function lxSeek(s){if(ready)pl.seekTo(s,true);}
function lxVol(v){vol=v;if(ready)pl.setVolume(v);}
function lxMute(m){muted=m;if(ready){if(m)pl.mute();else pl.unMute();}}
</script></body></html>"#;

    pub fn available() -> bool {
        true
    }

    pub struct WebPlayer {
        view: webkit6::WebView,
        state: Rc<RefCell<WebState>>,
    }

    impl WebPlayer {
        pub fn new(on_event: impl Fn(WebEvent) + 'static) -> Self {
            let view = webkit6::WebView::new();
            view.set_hexpand(true);
            view.set_vexpand(true);
            if let Some(s) = webkit6::prelude::WebViewExt::settings(&view) {
                s.set_enable_javascript(true);
                s.set_media_playback_requires_user_gesture(false);
                s.set_enable_developer_extras(false);
            }
            let state = Rc::new(RefCell::new(WebState::default()));
            let st = state.clone();
            let mut last_state = -2;
            view.connect_notify_local(Some("title"), move |v, _| {
                let title = v.title().map(|t| t.to_string()).unwrap_or_default();
                match parse_title(&title) {
                    Some(Ok(s)) => {
                        if s.state == 0 && last_state != 0 {
                            on_event(WebEvent::Ended);
                        }
                        last_state = s.state;
                        *st.borrow_mut() = s;
                    }
                    Some(Err(e)) => on_event(WebEvent::Error(e)),
                    None => {}
                }
            });
            view.load_html(PAGE, Some("https://localhost/"));
            WebPlayer { view, state }
        }

        pub fn widget(&self) -> gtk::Widget {
            self.view.clone().upcast()
        }

        fn js(&self, code: &str) {
            self.view
                .evaluate_javascript(code, None, None, gtk::gio::Cancellable::NONE, |_| {});
        }

        pub fn load(&self, id: &str) {
            *self.state.borrow_mut() = WebState { state: -1, pos: 0.0, dur: 0.0 };
            self.js(&format!("lxLoad('{id}')"));
        }
        pub fn pause(&self) {
            self.js("lxPause()");
        }
        pub fn resume(&self) {
            self.js("lxPlay()");
        }
        pub fn stop(&self) {
            self.js("lxStop()");
        }
        pub fn seek(&self, secs: f64) {
            self.js(&format!("lxSeek({secs:.1})"));
        }
        pub fn set_volume(&self, v: f64) {
            self.js(&format!("lxVol({})", (v.clamp(0.0, 1.0) * 100.0).round()));
        }
        pub fn set_mute(&self, m: bool) {
            self.js(&format!("lxMute({m})"));
        }
        pub fn position(&self) -> f64 {
            self.state.borrow().pos
        }
        pub fn duration(&self) -> f64 {
            self.state.borrow().dur
        }
    }
}

#[cfg(not(feature = "youtube-player"))]
mod imp {
    use super::*;

    pub fn available() -> bool {
        false
    }

    /// Placeholder used when Luxify was built without WebKitGTK.
    pub struct WebPlayer;

    impl WebPlayer {
        pub fn new(_on_event: impl Fn(WebEvent) + 'static) -> Self {
            WebPlayer
        }
        pub fn widget(&self) -> gtk::Widget {
            gtk::Box::new(gtk::Orientation::Vertical, 0).upcast()
        }
        pub fn load(&self, _id: &str) {}
        pub fn pause(&self) {}
        pub fn resume(&self) {}
        pub fn stop(&self) {}
        pub fn seek(&self, _secs: f64) {}
        pub fn set_volume(&self, _v: f64) {}
        pub fn set_mute(&self, _m: bool) {}
        pub fn position(&self) -> f64 {
            0.0
        }
        pub fn duration(&self) -> f64 {
            0.0
        }
    }
    use gtk::prelude::*;
}

pub use imp::{available, WebPlayer};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_state() {
        assert_eq!(
            parse_title("S|1|12.5|200.0"),
            Some(Ok(WebState { state: 1, pos: 12.5, dur: 200.0 }))
        );
        assert_eq!(parse_title("S|1|x|2"), None);
        assert!(matches!(parse_title("E|150|123"), Some(Err(_))));
        assert_eq!(parse_title("Luxify"), None);
    }

    #[test]
    fn extracts_ids() {
        assert_eq!(video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLx").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_id("https://youtu.be/dQw4w9WgXcQ?t=3").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_id("yt:dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(video_id("https://youtube.com/watch?v=short"), None);
        assert_eq!(video_id("/home/a/b.mp3"), None);
    }
}
