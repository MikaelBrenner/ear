use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tauri::{LogicalSize, Monitor, PhysicalPosition, WebviewWindow};

use super::OverlayController;
use crate::{
    domain::HudMonitorPosition,
    error::{EarError, EarResult},
    storage::ConfigStore,
};

const MINI_SIZE: (f64, f64) = (280.0, 56.0);
const FULL_SIZE: (f64, f64) = (640.0, 104.0);
const BOTTOM_MARGIN_PX: i32 = 32;
const EDGE_MARGIN_PX: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn clamp_to_work_area(
    position: (i32, i32),
    window_size: (u32, u32),
    area: WorkArea,
) -> (i32, i32) {
    let max_x = i64::from(area.x) + i64::from(area.width)
        - i64::from(window_size.0)
        - i64::from(EDGE_MARGIN_PX);
    let max_y = i64::from(area.y) + i64::from(area.height)
        - i64::from(window_size.1)
        - i64::from(EDGE_MARGIN_PX);
    let min_x = i64::from(area.x) + i64::from(EDGE_MARGIN_PX);
    let min_y = i64::from(area.y) + i64::from(EDGE_MARGIN_PX);
    let x = i64::from(position.0).clamp(min_x, max_x.max(min_x));
    let y = i64::from(position.1).clamp(min_y, max_y.max(min_y));
    (x as i32, y as i32)
}

pub fn default_position(window_size: (u32, u32), area: WorkArea) -> (i32, i32) {
    let x = i64::from(area.x) + (i64::from(area.width) - i64::from(window_size.0)) / 2;
    let y = i64::from(area.y) + i64::from(area.height)
        - i64::from(window_size.1)
        - i64::from(BOTTOM_MARGIN_PX);
    clamp_to_work_area((x as i32, y as i32), window_size, area)
}

pub struct NativeOverlayController {
    window: WebviewWindow,
    placements: Mutex<HashMap<String, (i32, i32)>>,
    mini_mode: Mutex<bool>,
    config: Arc<dyn ConfigStore>,
    #[cfg(target_os = "macos")]
    panel: tauri_nspanel::PanelHandle<tauri::Wry>,
}

impl NativeOverlayController {
    pub fn new(
        window: WebviewWindow,
        mini_mode: bool,
        positions: Vec<HudMonitorPosition>,
        config: Arc<dyn ConfigStore>,
    ) -> EarResult<Self> {
        window
            .set_focusable(false)
            .map_err(|error| EarError::Platform(error.to_string()))?;
        #[cfg(target_os = "windows")]
        super::windows::harden_hud_styles(
            window
                .hwnd()
                .map_err(|error| EarError::Platform(error.to_string()))?,
        )?;
        #[cfg(target_os = "macos")]
        let panel = super::macos::prepare_hud(&window)?;
        apply_size(&window, mini_mode)?;
        Ok(Self {
            window,
            placements: Mutex::new(
                positions
                    .into_iter()
                    .map(|position| (position.monitor_key, (position.x, position.y)))
                    .collect(),
            ),
            mini_mode: Mutex::new(mini_mode),
            config,
            #[cfg(target_os = "macos")]
            panel,
        })
    }

    fn monitor(&self) -> EarResult<Option<Monitor>> {
        let current = self
            .window
            .current_monitor()
            .map_err(|error| EarError::Platform(error.to_string()))?;
        if current.is_some() {
            return Ok(current);
        }
        self.window
            .primary_monitor()
            .map_err(|error| EarError::Platform(error.to_string()))
    }

    fn place_on_current_monitor(&self) -> EarResult<()> {
        let Some(monitor) = self.monitor()? else {
            return Ok(());
        };
        let key = monitor_key(&monitor);
        let size = self
            .window
            .outer_size()
            .map_err(|error| EarError::Platform(error.to_string()))?;
        let work_area = monitor.work_area();
        let area = WorkArea {
            x: work_area.position.x,
            y: work_area.position.y,
            width: work_area.size.width,
            height: work_area.size.height,
        };
        let saved = self
            .placements
            .lock()
            .map_err(|_| EarError::Platform("HUD placement lock is poisoned".to_string()))?
            .get(&key)
            .copied();
        let position = saved.unwrap_or_else(|| default_position((size.width, size.height), area));
        let position = clamp_to_work_area(position, (size.width, size.height), area);
        self.window
            .set_position(PhysicalPosition::new(position.0, position.1))
            .map_err(|error| EarError::Platform(error.to_string()))
    }

    fn persist_positions(&self) -> EarResult<()> {
        let mut positions = self
            .placements
            .lock()
            .map_err(|_| EarError::Platform("HUD placement lock is poisoned".to_string()))?
            .iter()
            .map(|(monitor_key, (x, y))| HudMonitorPosition {
                monitor_key: monitor_key.clone(),
                x: *x,
                y: *y,
            })
            .collect::<Vec<_>>();
        positions.sort_by(|left, right| left.monitor_key.cmp(&right.monitor_key));
        let mut settings = self.config.load_settings()?;
        settings.hud.positions = positions;
        self.config.save_settings(&settings)
    }
}

impl OverlayController for NativeOverlayController {
    fn show(&self) -> EarResult<()> {
        self.place_on_current_monitor()?;
        #[cfg(target_os = "windows")]
        super::windows::show_hud_no_activate(
            self.window
                .hwnd()
                .map_err(|error| EarError::Platform(error.to_string()))?,
        )?;
        #[cfg(target_os = "macos")]
        super::macos::show_hud_no_activate(&self.window, &self.panel)?;
        Ok(())
    }

    fn hide(&self) -> EarResult<()> {
        self.remember_current_position()?;
        self.persist_positions()?;
        #[cfg(target_os = "windows")]
        self.window
            .hide()
            .map_err(|error| EarError::Platform(error.to_string()))?;
        #[cfg(target_os = "macos")]
        super::macos::hide_hud_no_activate(&self.window, &self.panel)?;
        Ok(())
    }

    fn is_visible(&self) -> EarResult<bool> {
        #[cfg(target_os = "windows")]
        {
            self.window
                .is_visible()
                .map_err(|error| EarError::Platform(error.to_string()))
        }
        #[cfg(target_os = "macos")]
        {
            super::macos::hud_is_visible(&self.window, &self.panel)
        }
    }

    fn set_mini_mode(&self, mini_mode: bool) -> EarResult<()> {
        *self
            .mini_mode
            .lock()
            .map_err(|_| EarError::Platform("HUD size lock is poisoned".to_string()))? = mini_mode;
        apply_size(&self.window, mini_mode)?;
        self.place_on_current_monitor()?;
        #[cfg(target_os = "windows")]
        super::windows::harden_hud_styles(
            self.window
                .hwnd()
                .map_err(|error| EarError::Platform(error.to_string()))?,
        )?;
        self.persist_positions()?;
        Ok(())
    }

    fn remember_current_position(&self) -> EarResult<()> {
        let Some(monitor) = self.monitor()? else {
            return Ok(());
        };
        let position = self
            .window
            .outer_position()
            .map_err(|error| EarError::Platform(error.to_string()))?;
        self.placements
            .lock()
            .map_err(|_| EarError::Platform("HUD placement lock is poisoned".to_string()))?
            .insert(monitor_key(&monitor), (position.x, position.y));
        Ok(())
    }
}

impl Drop for NativeOverlayController {
    fn drop(&mut self) {
        if let Err(error) = self.persist_positions() {
            tracing::debug!(%error, "failed to persist HUD positions during shutdown");
        }
    }
}

fn apply_size(window: &WebviewWindow, mini_mode: bool) -> EarResult<()> {
    let (width, height) = if mini_mode { MINI_SIZE } else { FULL_SIZE };
    window
        .set_size(LogicalSize::new(width, height))
        .map_err(|error| EarError::Platform(error.to_string()))
}

fn monitor_key(monitor: &Monitor) -> String {
    monitor.name().cloned().unwrap_or_else(|| {
        let position = monitor.position();
        let size = monitor.size();
        format!(
            "{}:{}:{}:{}",
            position.x, position.y, size.width, size.height
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_to_negative_origin_monitor() {
        let area = WorkArea {
            x: -1_920,
            y: -200,
            width: 1_920,
            height: 1_080,
        };
        assert_eq!(
            clamp_to_work_area((-5_000, 2_000), (300, 80), area),
            (-1_908, 788)
        );
        assert_eq!(clamp_to_work_area((0, 0), (300, 80), area), (-312, 0));
    }

    #[test]
    fn default_is_bottom_center_with_margin() {
        let area = WorkArea {
            x: 0,
            y: 0,
            width: 1_920,
            height: 1_080,
        };
        assert_eq!(default_position((640, 104), area), (640, 944));
    }

    #[test]
    fn tiny_work_area_does_not_overflow() {
        let area = WorkArea {
            x: -20,
            y: -20,
            width: 20,
            height: 20,
        };
        let position = clamp_to_work_area((0, 0), (300, 80), area);
        assert_eq!(position, (-8, -8));
    }
}
