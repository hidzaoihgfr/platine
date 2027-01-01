//! Ce que Windows montre de la musique : le titre, la pochette et les touches du clavier, au nom de Platine.
//! Le moteur d'affichage saurait le faire, mais Windows écrirait alors « Application inconnue ».
//! Et ce qu'il sait du moment : un jeu en plein écran, une connexion comptée.
use serde::Deserialize;
use std::path::PathBuf;
use tauri::{Emitter, Manager, WebviewWindow};
use windows::{
    core::{factory, Result, HSTRING},
    Foundation::{TimeSpan, TypedEventHandler},
    Networking::Connectivity::{NetworkCostType, NetworkInformation},
    Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsTimelineProperties},
    Storage::{StorageFile, Streams::RandomAccessStreamReference},
    Win32::{
        System::WinRT::ISystemMediaTransportControlsInterop,
        UI::Shell::{SHQueryUserNotificationState, SetCurrentProcessExplicitAppUserModelID, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
    },
};

/// Pourquoi l'envoi de la musique en ligne doit patienter, s'il le doit.
pub fn brake() -> Option<&'static str> {
    if unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| [QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN].contains(&s)) {
        return Some("En pause pendant ton plein écran, pour lui laisser toute la connexion.");
    }
    let cost = NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.GetConnectionCost()).and_then(|c| c.NetworkCostType());
    matches!(cost, Ok(NetworkCostType::Fixed | NetworkCostType::Variable)).then_some("En pause : la connexion de ce PC est limitée.")
}

/// Le même que celui du raccourci posé par l'installateur : c'est ainsi que Windows retrouve le nom et l'icône.
pub fn introduce(identifier: &str) {
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(identifier)) };
}

#[derive(Deserialize, Default)]
pub struct Now {
    title: String,
    artist: String,
    album: String,
    /// La pochette, telle que le cœur la range.
    picture: Option<String>,
    playing: bool,
    position: f64,
    duration: f64,
}

pub struct Panel {
    controls: SystemMediaTransportControls,
    /// Ce qui est affiché : la pochette n'est relue que si le morceau change.
    shown: std::sync::Mutex<Option<(String, String, Option<String>)>>,
}

/// Celui de la fenêtre ouverte, s'il y en a une.
#[derive(Default)]
pub struct Slot(pub std::sync::Mutex<Option<Panel>>);

impl Drop for Panel {
    fn drop(&mut self) {
        let _ = self.controls.SetIsEnabled(false);
    }
}

impl Panel {
    pub fn new(w: &WebviewWindow) -> Result<Self> {
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let hwnd = w.hwnd().map_err(|_| windows::core::Error::from_thread())?;
        let c: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
        c.SetIsEnabled(false)?;
        for set in [SystemMediaTransportControls::SetIsPlayEnabled, SystemMediaTransportControls::SetIsPauseEnabled, SystemMediaTransportControls::SetIsStopEnabled, SystemMediaTransportControls::SetIsNextEnabled, SystemMediaTransportControls::SetIsPreviousEnabled] {
            set(&c, true)?;
        }
        let app = w.app_handle().clone();
        c.ButtonPressed(&TypedEventHandler::new(move |_, e: windows::core::Ref<windows::Media::SystemMediaTransportControlsButtonPressedEventArgs>| {
            let what = match e.ok()?.Button()? {
                Button::Play => "play",
                Button::Pause | Button::Stop => "pause",
                Button::Next => "next",
                Button::Previous => "previous",
                _ => return Ok(()),
            };
            let _ = app.emit("media", serde_json::json!({ "what": what }));
            Ok(())
        }))?;
        let app = w.app_handle().clone();
        c.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, e: windows::core::Ref<windows::Media::PlaybackPositionChangeRequestedEventArgs>| {
            let at = e.ok()?.RequestedPlaybackPosition()?.Duration as f64 / 1e7;
            let _ = app.emit("media", serde_json::json!({ "what": "seek", "at": at }));
            Ok(())
        }))?;
        Ok(Self { controls: c, shown: Default::default() })
    }

    /// `picture` : où trouver une pochette sur le disque.
    pub fn show(&self, now: Option<Now>, picture: impl Fn(&str) -> Option<PathBuf>) -> Result<()> {
        let c = &self.controls;
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        let Some(now) = now else {
            *shown = None;
            c.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
            return c.SetIsEnabled(false);
        };
        let same = Some((now.title.clone(), now.artist.clone(), now.picture.clone()));
        if *shown != same {
            let u = c.DisplayUpdater()?;
            u.ClearAll()?;
            u.SetType(MediaPlaybackType::Music)?;
            let m = u.MusicProperties()?;
            m.SetTitle(&HSTRING::from(&now.title))?;
            m.SetArtist(&HSTRING::from(&now.artist))?;
            m.SetAlbumTitle(&HSTRING::from(&now.album))?;
            // Sans pochette, le titre suffit.
            if let Some(file) = now.picture.as_deref().and_then(picture) {
                let read = || u.SetThumbnail(&RandomAccessStreamReference::CreateFromFile(&StorageFile::GetFileFromPathAsync(&HSTRING::from(file.as_path()))?.join()?)?);
                let _ = read();
            }
            u.Update()?;
            *shown = same;
        }
        c.SetIsEnabled(true)?;
        c.SetPlaybackStatus(if now.playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
        let time = |s: f64| TimeSpan { Duration: (s.max(0.0) * 1e7) as i64 };
        let t = SystemMediaTransportControlsTimelineProperties::new()?;
        t.SetEndTime(time(now.duration))?;
        t.SetMaxSeekTime(time(now.duration))?;
        t.SetPosition(time(now.position.min(now.duration)))?;
        c.UpdateTimelineProperties(&t)
    }
}
