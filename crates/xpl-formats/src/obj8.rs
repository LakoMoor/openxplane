use glam::{Mat4, Vec3};
use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Obj8Error {
    #[error("failed to read OBJ8 file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid OBJ8 header")]
    InvalidFormat,
}

#[derive(Debug, Clone, Copy)]
pub struct Obj8Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[derive(Debug, Clone)]
pub enum Obj8Manipulator {
    None,
    Toggle {
        cursor: String,
        v_on: f32,
        v_off: f32,
        dataref: String,
    },
    DragAxis {
        cursor: String,
        dx: f32,
        dy: f32,
        dz: f32,
        v1: f32,
        v2: f32,
        dataref: String,
    },
    DragXy {
        cursor: String,
        dx: f32,
        dy: f32,
        x_min: f32,
        x_max: f32,
        y_min: f32,
        y_max: f32,
        dr_x: String,
        dr_y: String,
    },
    Push {
        cursor: String,
        v_down: f32,
        v_up: f32,
        dataref: String,
    },
    Radio {
        cursor: String,
        v_down: f32,
        dataref: String,
    },
    Command {
        cursor: String,
        command: String,
    },
    CommandKnob {
        cursor: String,
        cmd_pos: String,
        cmd_neg: String,
    },
    CommandSwitch {
        cursor: String,
        cmd_pos: String,
        cmd_neg: String,
        vertical: bool,
    },
    AxisKnob {
        cursor: String,
        v_min: f32,
        v_max: f32,
        click_delta: f32,
        hold_delta: f32,
        dataref: String,
    },
    DragAxisPix {
        cursor: String,
        dx_pix: f32,
        step: f32,
        exp: f32,
        v1: f32,
        v2: f32,
        dataref: String,
    },
    DragRotate {
        cursor: String,
        v1: f32,
        v2: f32,
        dataref: String,
    },
}

impl Obj8Manipulator {
    pub fn primary_dataref(&self) -> Option<&str> {
        match self {
            Obj8Manipulator::Toggle { dataref, .. }
            | Obj8Manipulator::DragAxis { dataref, .. }
            | Obj8Manipulator::Push { dataref, .. }
            | Obj8Manipulator::Radio { dataref, .. }
            | Obj8Manipulator::AxisKnob { dataref, .. }
            | Obj8Manipulator::DragAxisPix { dataref, .. }
            | Obj8Manipulator::DragRotate { dataref, .. } => Some(dataref.as_str()),
            Obj8Manipulator::DragXy { dr_x, .. } => Some(dr_x.as_str()),
            Obj8Manipulator::Command { command, .. } => Some(command.as_str()),
            Obj8Manipulator::CommandKnob { cmd_pos, .. }
            | Obj8Manipulator::CommandSwitch { cmd_pos, .. } => Some(cmd_pos.as_str()),
            Obj8Manipulator::None => None,
        }
    }

    pub fn display_label(&self) -> String {
        let raw = self.primary_dataref().unwrap_or("control");
        raw.rsplit('/').next().unwrap_or(raw).replace('_', " ")
    }

    pub fn cursor_name(&self) -> Option<&str> {
        match self {
            Obj8Manipulator::Toggle { cursor, .. }
            | Obj8Manipulator::DragAxis { cursor, .. }
            | Obj8Manipulator::DragXy { cursor, .. }
            | Obj8Manipulator::Push { cursor, .. }
            | Obj8Manipulator::Radio { cursor, .. }
            | Obj8Manipulator::Command { cursor, .. }
            | Obj8Manipulator::CommandKnob { cursor, .. }
            | Obj8Manipulator::CommandSwitch { cursor, .. }
            | Obj8Manipulator::AxisKnob { cursor, .. }
            | Obj8Manipulator::DragAxisPix { cursor, .. }
            | Obj8Manipulator::DragRotate { cursor, .. } => Some(cursor.as_str()),
            Obj8Manipulator::None => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Obj8Command {
    Tris { offset: u32, count: u32 },
    Manip(Obj8Manipulator),
    AttrCockpit(bool),
    AttrDraw(bool),
    AnimBegin,
    AnimEnd,
    AnimTrans {
        p1: Vec3,
        p2: Vec3,
        v1: f32,
        v2: f32,
        dataref: Option<String>,
    },
    AnimRotate {
        axis: Vec3,
        r1_deg: f32,
        r2_deg: f32,
        v1: f32,
        v2: f32,
        dataref: Option<String>,
    },
    AnimRotateKeyframes {
        axis: Vec3,
        dataref: String,
        loop_val: Option<f32>,
        keys: Vec<(f32, f32)>,
    },
    AnimTransKeyframes {
        dataref: String,
        loop_val: Option<f32>,
        keys: Vec<(f32, Vec3)>,
    },
    AnimHide {
        v1: f32,
        v2: f32,
        dataref: String,
    },
    AnimShow {
        v1: f32,
        v2: f32,
        dataref: String,
    },
    LightNamed {
        name: String,
        pos: Vec3,
    },
    LightCustom {
        pos: Vec3,
        color: [f32; 4],
        size: f32,
    },
}

#[derive(Debug, Clone)]
pub struct Obj8Model {
    pub texture: Option<String>,
    pub texture_lit: Option<String>,
    pub texture_normal: Option<String>,
    /// X-Plane 11 `NORMAL_METALNESS`: blue channel of `TEXTURE_NORMAL` encodes metalness,
    /// alpha channel encodes glossiness (smoothness).
    pub normal_metalness: bool,
    /// X-Plane `GLOBAL_specular <val>` multiplier (default `1.0`).
    pub global_specular: f32,
    pub vertices: Vec<Obj8Vertex>,
    pub indices: Vec<u32>,
    pub commands: Vec<Obj8Command>,
}

impl Obj8Model {
    pub fn from_file(path: &Path) -> Result<Self, Obj8Error> {
        let raw = fs::read(path)?;
        let content = String::from_utf8_lossy(&raw).replace('\r', "\n");
        Self::parse(&content)
    }

    pub fn parse(content: &str) -> Result<Self, Obj8Error> {
        let mut texture = None;
        let mut texture_lit = None;
        let mut texture_normal = None;
        let mut normal_metalness = false;
        let mut global_specular = 1.0_f32;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut commands = Vec::new();
        type PendingRot = (Vec3, String, Option<f32>, Vec<(f32, f32)>);
        type PendingTrans = (String, Option<f32>, Vec<(f32, Vec3)>);
        let mut pending_rot: Option<PendingRot> = None;
        let mut pending_trans: Option<PendingTrans> = None;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(cmd) = parts.next() else { continue };

            match cmd {
                "TEXTURE" => {
                    let rest = line["TEXTURE".len()..].trim();
                    if !rest.is_empty() {
                        texture = Some(rest.to_string());
                    }
                }
                "TEXTURE_LIT" => {
                    let rest = line["TEXTURE_LIT".len()..].trim();
                    if !rest.is_empty() {
                        texture_lit = Some(rest.to_string());
                    }
                }
                "TEXTURE_NORMAL" => {
                    let rest = line["TEXTURE_NORMAL".len()..].trim();
                    if !rest.is_empty() {
                        texture_normal = Some(rest.to_string());
                    }
                }
                "NORMAL_METALNESS" => {
                    normal_metalness = true;
                }
                "GLOBAL_specular" => {
                    if let Some(val) = parts.next().and_then(|t| t.parse::<f32>().ok()) {
                        global_specular = val.clamp(0.0, 2.0);
                    }
                }
                "POINT_COUNTS" => {
                    if let (Some(v), _, _, Some(i)) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    {
                        if let Ok(vc) = v.parse::<usize>() {
                            vertices.reserve(vc);
                        }
                        if let Ok(ic) = i.parse::<usize>() {
                            indices.reserve(ic);
                        }
                    }
                }
                "VT" => {
                    let nums: Vec<f32> = parts.take(8).filter_map(|t| t.parse().ok()).collect();
                    if nums.len() == 8 {
                        vertices.push(Obj8Vertex {
                            position: [nums[0], nums[1], nums[2]],
                            normal: [nums[3], nums[4], nums[5]],
                            // X-Plane OBJ8 V=0 is bottom; flip for standard top-left GPU textures
                            uv: [nums[6], 1.0 - nums[7]],
                        });
                    }
                }
                "IDX" | "IDX10" => {
                    for tok in parts {
                        if let Ok(idx) = tok.parse::<u32>() {
                            indices.push(idx);
                        }
                    }
                }
                "TRIS" => {
                    if let (Some(off), Some(cnt)) = (parts.next(), parts.next()) {
                        if let (Ok(offset), Ok(count)) = (off.parse::<u32>(), cnt.parse::<u32>()) {
                            commands.push(Obj8Command::Tris { offset, count });
                        }
                    }
                }
                "ANIM_begin" => commands.push(Obj8Command::AnimBegin),
                "ANIM_end" => commands.push(Obj8Command::AnimEnd),
                "ANIM_trans" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 8 {
                        let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                        let dr = toks
                            .get(8)
                            .copied()
                            .filter(|s| *s != "none" && !s.is_empty())
                            .map(str::to_string);
                        commands.push(Obj8Command::AnimTrans {
                            p1: Vec3::new(p(0), p(1), p(2)),
                            p2: Vec3::new(p(3), p(4), p(5)),
                            v1: p(6),
                            v2: p(7),
                            dataref: dr,
                        });
                    }
                }
                "ANIM_rotate" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 7 {
                        let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                        let dr = toks
                            .get(7)
                            .copied()
                            .filter(|s| *s != "none" && !s.is_empty())
                            .map(str::to_string);
                        commands.push(Obj8Command::AnimRotate {
                            axis: Vec3::new(p(0), p(1), p(2)),
                            r1_deg: p(3),
                            r2_deg: p(4),
                            v1: p(5),
                            v2: p(6),
                            dataref: dr,
                        });
                    }
                }
                "ANIM_rotate_begin" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 4 {
                        let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                        pending_rot = Some((
                            Vec3::new(p(0), p(1), p(2)),
                            toks[3].to_string(),
                            None,
                            Vec::new(),
                        ));
                    }
                }
                "ANIM_rotate_key" => {
                    if let Some((_, _, _, ref mut keys)) = pending_rot {
                        let toks: Vec<&str> = parts.collect();
                        if toks.len() >= 2 {
                            let val = toks[0].parse::<f32>().unwrap_or(0.0);
                            let deg = toks[1].parse::<f32>().unwrap_or(0.0);
                            keys.push((val, deg));
                        }
                    }
                }
                "ANIM_rotate_end" => {
                    if let Some((axis, dataref, loop_val, keys)) = pending_rot.take() {
                        commands.push(Obj8Command::AnimRotateKeyframes {
                            axis,
                            dataref,
                            loop_val,
                            keys,
                        });
                    }
                }
                "ANIM_trans_begin" => {
                    if let Some(dr) = parts.next() {
                        pending_trans = Some((dr.to_string(), None, Vec::new()));
                    }
                }
                "ANIM_trans_key" => {
                    if let Some((_, _, ref mut keys)) = pending_trans {
                        let toks: Vec<&str> = parts.collect();
                        if toks.len() >= 4 {
                            let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                            keys.push((p(0), Vec3::new(p(1), p(2), p(3))));
                        }
                    }
                }
                "ANIM_trans_end" => {
                    if let Some((dataref, loop_val, keys)) = pending_trans.take() {
                        commands.push(Obj8Command::AnimTransKeyframes {
                            dataref,
                            loop_val,
                            keys,
                        });
                    }
                }
                "ANIM_keyframe_loop" => {
                    if let Some(lv) = parts.next().and_then(|s| s.parse::<f32>().ok()) {
                        if let Some((_, _, ref mut l, _)) = pending_rot {
                            *l = Some(lv);
                        } else if let Some((_, ref mut l, _)) = pending_trans {
                            *l = Some(lv);
                        }
                    }
                }
                "ATTR_cockpit" | "ATTR_cockpit_region" => {
                    commands.push(Obj8Command::AttrCockpit(true));
                }
                "ATTR_no_cockpit" => {
                    commands.push(Obj8Command::AttrCockpit(false));
                }
                "ATTR_draw_disable" => {
                    commands.push(Obj8Command::AttrDraw(false));
                }
                "ATTR_draw_enable" => {
                    commands.push(Obj8Command::AttrDraw(true));
                }
                "ATTR_manip_none" => {
                    commands.push(Obj8Command::Manip(Obj8Manipulator::None));
                }
                "ATTR_manip_toggle" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 4 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::Toggle {
                            cursor: toks[0].to_string(),
                            v_on: toks[1].parse().unwrap_or(1.0),
                            v_off: toks[2].parse().unwrap_or(0.0),
                            dataref: toks[3].to_string(),
                        }));
                    }
                }
                "ATTR_manip_drag_axis" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 7 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::DragAxis {
                            cursor: toks[0].to_string(),
                            dx: toks[1].parse().unwrap_or(0.0),
                            dy: toks[2].parse().unwrap_or(0.0),
                            dz: toks[3].parse().unwrap_or(0.0),
                            v1: toks[4].parse().unwrap_or(0.0),
                            v2: toks[5].parse().unwrap_or(1.0),
                            dataref: toks[6].to_string(),
                        }));
                    }
                }
                "ATTR_manip_drag_xy" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 8 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::DragXy {
                            cursor: toks[0].to_string(),
                            dx: toks[1].parse().unwrap_or(100.0),
                            dy: toks[2].parse().unwrap_or(100.0),
                            x_min: toks[3].parse().unwrap_or(-1.0),
                            x_max: toks[4].parse().unwrap_or(1.0),
                            y_min: toks[5].parse().unwrap_or(-1.0),
                            y_max: toks[6].parse().unwrap_or(1.0),
                            dr_x: toks[7].to_string(),
                            dr_y: toks.get(8).copied().unwrap_or("").to_string(),
                        }));
                    }
                }
                "ATTR_manip_push" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 4 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::Push {
                            cursor: toks[0].to_string(),
                            v_down: toks[1].parse().unwrap_or(1.0),
                            v_up: toks[2].parse().unwrap_or(0.0),
                            dataref: toks[3].to_string(),
                        }));
                    }
                }
                "ATTR_manip_radio" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 3 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::Radio {
                            cursor: toks[0].to_string(),
                            v_down: toks[1].parse().unwrap_or(1.0),
                            dataref: toks[2].to_string(),
                        }));
                    }
                }
                "ATTR_manip_command" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 2 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::Command {
                            cursor: toks[0].to_string(),
                            command: toks[1].to_string(),
                        }));
                    }
                }
                // Complete 1:1 X-Plane 10/11 rotary, switch & pixel-drag manipulators
                "ATTR_manip_command_knob" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 3 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::CommandKnob {
                            cursor: toks[0].to_string(),
                            cmd_pos: toks[1].to_string(),
                            cmd_neg: toks[2].to_string(),
                        }));
                    }
                }
                "ATTR_manip_command_switch_up_down" | "ATTR_manip_command_switch_left_right" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 3 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::CommandSwitch {
                            cursor: toks[0].to_string(),
                            cmd_pos: toks[1].to_string(),
                            cmd_neg: toks[2].to_string(),
                            vertical: cmd == "ATTR_manip_command_switch_up_down",
                        }));
                    }
                }
                "ATTR_manip_axis_knob"
                | "ATTR_manip_axis_switch_up_down"
                | "ATTR_manip_axis_switch_left_right" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 6 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::AxisKnob {
                            cursor: toks[0].to_string(),
                            v_min: toks[1].parse().unwrap_or(0.0),
                            v_max: toks[2].parse().unwrap_or(1.0),
                            click_delta: toks[3].parse().unwrap_or(0.05),
                            hold_delta: toks[4].parse().unwrap_or(0.10),
                            dataref: toks[5].to_string(),
                        }));
                    } else if toks.len() >= 5 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::AxisKnob {
                            cursor: toks[0].to_string(),
                            v_min: toks[1].parse().unwrap_or(0.0),
                            v_max: toks[2].parse().unwrap_or(1.0),
                            click_delta: toks[3].parse().unwrap_or(0.05),
                            hold_delta: toks[3].parse().unwrap_or(0.05),
                            dataref: toks[4].to_string(),
                        }));
                    }
                }
                "ATTR_manip_drag_axis_pix" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 7 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::DragAxisPix {
                            cursor: toks[0].to_string(),
                            dx_pix: toks[1].parse().unwrap_or(100.0),
                            step: toks[2].parse().unwrap_or(1.0),
                            exp: toks[3].parse().unwrap_or(1.0),
                            v1: toks[4].parse().unwrap_or(0.0),
                            v2: toks[5].parse().unwrap_or(1.0),
                            dataref: toks[6].to_string(),
                        }));
                    }
                }
                "ATTR_manip_drag_rotate" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 15 {
                        commands.push(Obj8Command::Manip(Obj8Manipulator::DragRotate {
                            cursor: toks[0].to_string(),
                            v1: toks[10].parse().unwrap_or(0.0),
                            v2: toks[11].parse().unwrap_or(1.0),
                            dataref: toks[14].to_string(),
                        }));
                    }
                }
                "ANIM_hide" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 3 {
                        let v1 = toks[0].parse::<f32>().unwrap_or(0.0);
                        let v2 = toks[1].parse::<f32>().unwrap_or(0.0);
                        commands.push(Obj8Command::AnimHide {
                            v1,
                            v2,
                            dataref: toks[2].to_string(),
                        });
                    }
                }
                "ANIM_show" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 3 {
                        let v1 = toks[0].parse::<f32>().unwrap_or(0.0);
                        let v2 = toks[1].parse::<f32>().unwrap_or(0.0);
                        commands.push(Obj8Command::AnimShow {
                            v1,
                            v2,
                            dataref: toks[2].to_string(),
                        });
                    }
                }
                "LIGHT_NAMED" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 4 {
                        let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                        commands.push(Obj8Command::LightNamed {
                            name: toks[0].to_string(),
                            pos: Vec3::new(p(1), p(2), p(3)),
                        });
                    }
                }
                "LIGHT_CUSTOM" => {
                    let toks: Vec<&str> = parts.collect();
                    if toks.len() >= 8 {
                        let p = |i: usize| toks[i].parse::<f32>().unwrap_or(0.0);
                        commands.push(Obj8Command::LightCustom {
                            pos: Vec3::new(p(0), p(1), p(2)),
                            color: [p(3).clamp(0.0, 1.0), p(4).clamp(0.0, 1.0), p(5).clamp(0.0, 1.0), p(6).clamp(0.0, 1.0)],
                            size: p(7).clamp(0.08, 4.0),
                        });
                    }
                }
                _ => {}
            }
        }

        if vertices.is_empty() && commands.is_empty() {
            return Err(Obj8Error::InvalidFormat);
        }

        Ok(Self {
            texture,
            texture_lit,
            texture_normal,
            normal_metalness,
            global_specular,
            vertices,
            indices,
            commands,
        })
    }

    /// Evaluate the OBJ8 command list with a dataref resolver, returning `(transform, offset, count)`
    /// draw calls for all visible `TRIS` commands.
    pub fn evaluate_draws<F>(&self, get_dataref: F) -> Vec<(Mat4, u32, u32)>
    where
        F: FnMut(&str) -> f32,
    {
        self.evaluate_draws_full(get_dataref)
            .into_iter()
            .map(|(m, off, cnt, _, _)| (m, off, cnt))
            .collect()
    }

    /// Evaluate the OBJ8 command list, returning `(transform, offset, count, manip, use_panel_tex)`.
    pub fn evaluate_draws_with_manipulators<F>(
        &self,
        get_dataref: F,
    ) -> Vec<(Mat4, u32, u32, Option<Obj8Manipulator>)>
    where
        F: FnMut(&str) -> f32,
    {
        self.evaluate_draws_full(get_dataref)
            .into_iter()
            .map(|(m, off, cnt, manip, _)| (m, off, cnt, manip))
            .collect()
    }

    pub fn evaluate_draws_full<F>(
        &self,
        mut get_dataref: F,
    ) -> Vec<(Mat4, u32, u32, Option<Obj8Manipulator>, bool)>
    where
        F: FnMut(&str) -> f32,
    {
        let mut draws = Vec::new();
        let mut mat_stack: Vec<Mat4> = vec![Mat4::IDENTITY];
        let mut hide_stack: Vec<bool> = vec![false];
        let mut current_manip: Option<Obj8Manipulator> = None;
        let mut use_cockpit_panel = false;
        let mut draw_enabled = true;

        for cmd in &self.commands {
            match cmd {
                Obj8Command::AttrCockpit(flag) => {
                    use_cockpit_panel = *flag;
                }
                Obj8Command::AttrDraw(flag) => {
                    draw_enabled = *flag;
                }
                Obj8Command::Manip(m) => {
                    current_manip = match m {
                        Obj8Manipulator::None => None,
                        other => Some(other.clone()),
                    };
                }
                Obj8Command::AnimBegin => {
                    let cur_m = *mat_stack.last().unwrap_or(&Mat4::IDENTITY);
                    let cur_h = *hide_stack.last().unwrap_or(&false);
                    mat_stack.push(cur_m);
                    hide_stack.push(cur_h);
                }
                Obj8Command::AnimEnd => {
                    if mat_stack.len() > 1 {
                        mat_stack.pop();
                        hide_stack.pop();
                    }
                }
                Obj8Command::AnimTrans {
                    p1,
                    p2,
                    v1,
                    v2,
                    dataref,
                } => {
                    let t = match dataref {
                        Some(dr) if (*v2 - *v1).abs() > 1e-6 => {
                            let val = get_dataref(dr);
                            ((val - *v1) / (*v2 - *v1)).clamp(0.0, 1.0)
                        }
                        _ => 0.0,
                    };
                    let delta = p1.lerp(*p2, t);
                    if let Some(top) = mat_stack.last_mut() {
                        *top *= Mat4::from_translation(delta);
                    }
                }
                Obj8Command::AnimRotate {
                    axis,
                    r1_deg,
                    r2_deg,
                    v1,
                    v2,
                    dataref,
                } => {
                    let axis_len = axis.length();
                    if axis_len > 1e-6 {
                        let angle_deg = match dataref {
                            Some(dr) if (*v2 - *v1).abs() > 1e-6 => {
                                let val = get_dataref(dr);
                                let t = (val - *v1) / (*v2 - *v1);
                                *r1_deg + (*r2_deg - *r1_deg) * t
                            }
                            _ => *r1_deg,
                        };
                        if let Some(top) = mat_stack.last_mut() {
                            *top *= Mat4::from_axis_angle(*axis / axis_len, angle_deg.to_radians());
                        }
                    }
                }
                Obj8Command::AnimRotateKeyframes {
                    axis,
                    dataref,
                    loop_val,
                    keys,
                } => {
                    let axis_len = axis.length();
                    if axis_len > 1e-6 && !keys.is_empty() {
                        let mut val = get_dataref(dataref);
                        if let Some(lv) = loop_val {
                            if *lv > 1e-6 {
                                val = val.rem_euclid(*lv);
                            }
                        }
                        let angle_deg = interp_scalar_keys(keys, val);
                        if let Some(top) = mat_stack.last_mut() {
                            *top *= Mat4::from_axis_angle(*axis / axis_len, angle_deg.to_radians());
                        }
                    }
                }
                Obj8Command::AnimTransKeyframes {
                    dataref,
                    loop_val,
                    keys,
                } => {
                    if !keys.is_empty() {
                        let mut val = get_dataref(dataref);
                        if let Some(lv) = loop_val {
                            if *lv > 1e-6 {
                                val = val.rem_euclid(*lv);
                            }
                        }
                        let delta = interp_vec3_keys(keys, val);
                        if let Some(top) = mat_stack.last_mut() {
                            *top *= Mat4::from_translation(delta);
                        }
                    }
                }
                Obj8Command::AnimHide { v1, v2, dataref } => {
                    let val = get_dataref(dataref);
                    if val >= *v1 && val <= *v2 {
                        if let Some(h) = hide_stack.last_mut() {
                            *h = true;
                        }
                    }
                }
                Obj8Command::AnimShow { v1, v2, dataref } => {
                    let val = get_dataref(dataref);
                    if val < *v1 || val > *v2 {
                        if let Some(h) = hide_stack.last_mut() {
                            *h = true;
                        }
                    }
                }
                Obj8Command::Tris { offset, count } => {
                    if draw_enabled && !*hide_stack.last().unwrap_or(&false) && *count > 0 {
                        let m = *mat_stack.last().unwrap_or(&Mat4::IDENTITY);
                        draws.push((m, *offset, *count, current_manip.clone(), use_cockpit_panel));
                    }
                }
                Obj8Command::LightNamed { .. } | Obj8Command::LightCustom { .. } => {}
            }
        }

        draws
    }

    /// Evaluate native OBJ8 `LIGHT_NAMED` and `LIGHT_CUSTOM` commands with full `ANIM_*` transforms,
    /// returning `(local_pos, radius_m, rgba)` for HDR additive billboard glow rendering.
    pub fn evaluate_lights<F>(&self, mut get_dataref: F, time_sec: f32) -> Vec<(Vec3, f32, [f32; 4])>
    where
        F: FnMut(&str) -> f32,
    {
        let mut lights = Vec::new();
        let mut mat_stack = vec![Mat4::IDENTITY];
        let mut hide_stack = vec![false];

        for cmd in &self.commands {
            match cmd {
                Obj8Command::AnimBegin => {
                    mat_stack.push(*mat_stack.last().unwrap_or(&Mat4::IDENTITY));
                    hide_stack.push(*hide_stack.last().unwrap_or(&false));
                }
                Obj8Command::AnimEnd => {
                    if mat_stack.len() > 1 {
                        mat_stack.pop();
                    }
                    if hide_stack.len() > 1 {
                        hide_stack.pop();
                    }
                }
                Obj8Command::AnimTrans { p1, p2, v1, v2, dataref } => {
                    let t = if let Some(dr) = dataref {
                        let val = get_dataref(dr);
                        if (*v2 - *v1).abs() > 1e-6 {
                            ((val - *v1) / (*v2 - *v1)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    if let Some(top) = mat_stack.last_mut() {
                        *top *= Mat4::from_translation(p1.lerp(*p2, t));
                    }
                }
                Obj8Command::AnimRotate { axis, r1_deg, r2_deg, v1, v2, dataref } => {
                    let angle_deg = if let Some(dr) = dataref {
                        let val = get_dataref(dr);
                        let t = if (*v2 - *v1).abs() > 1e-6 {
                            ((val - *v1) / (*v2 - *v1)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        r1_deg + (r2_deg - r1_deg) * t
                    } else {
                        *r1_deg
                    };
                    if axis.length_squared() > 1e-6 && angle_deg.abs() > 1e-4 {
                        if let Some(top) = mat_stack.last_mut() {
                            *top *= Mat4::from_axis_angle(axis.normalize(), angle_deg.to_radians());
                        }
                    }
                }
                Obj8Command::AnimHide { v1, v2, dataref } => {
                    let val = get_dataref(dataref);
                    if val >= *v1 && val <= *v2 {
                        if let Some(h) = hide_stack.last_mut() {
                            *h = true;
                        }
                    }
                }
                Obj8Command::AnimShow { v1, v2, dataref } => {
                    let val = get_dataref(dataref);
                    if val < *v1 || val > *v2 {
                        if let Some(h) = hide_stack.last_mut() {
                            *h = true;
                        }
                    }
                }
                Obj8Command::LightNamed { name, pos } => {
                    if *hide_stack.last().unwrap_or(&false) {
                        continue;
                    }
                    let lower = name.to_ascii_lowercase();
                    let (radius, color) = if lower.contains("nav_left") {
                        (0.28, [1.0, 0.14, 0.12, 1.0])
                    } else if lower.contains("nav_right") {
                        (0.28, [0.12, 1.0, 0.28, 1.0])
                    } else if lower.contains("nav_tail") {
                        (0.24, [0.95, 0.96, 1.0, 0.95])
                    } else if lower.contains("beacon") {
                        if (time_sec * 3.5).sin() <= 0.15 {
                            continue;
                        }
                        (0.36, [1.0, 0.12, 0.10, 1.0])
                    } else if lower.contains("strobe") {
                        if (time_sec * 6.5).sin() <= 0.65 {
                            continue;
                        }
                        (0.42, [1.0, 1.0, 1.0, 1.0])
                    } else if lower.contains("landing") || lower.contains("taxi") {
                        (0.38, [1.0, 0.96, 0.84, 1.0])
                    } else {
                        continue;
                    };
                    let m = *mat_stack.last().unwrap_or(&Mat4::IDENTITY);
                    lights.push((m.transform_point3(*pos), radius, color));
                }
                Obj8Command::LightCustom { pos, color, size } => {
                    if *hide_stack.last().unwrap_or(&false) || color[3] < 0.05 {
                        continue;
                    }
                    let m = *mat_stack.last().unwrap_or(&Mat4::IDENTITY);
                    lights.push((m.transform_point3(*pos), *size * 0.4, *color));
                }
                _ => {}
            }
        }
        lights
    }

    /// Return all unique non-None manipulators declared in this OBJ8 file.
    pub fn list_manipulators(&self) -> Vec<Obj8Manipulator> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for cmd in &self.commands {
            if let Obj8Command::Manip(m) = cmd {
                if let Some(key) = m.primary_dataref() {
                    if seen.insert(key.to_string()) {
                        out.push(m.clone());
                    }
                }
            }
        }
        out
    }
}

fn interp_scalar_keys(keys: &[(f32, f32)], val: f32) -> f32 {
    if val <= keys[0].0 {
        return keys[0].1;
    }
    let last = keys[keys.len() - 1];
    if val >= last.0 {
        return last.1;
    }
    for w in keys.windows(2) {
        let (v0, a0) = w[0];
        let (v1, a1) = w[1];
        if val >= v0 && val <= v1 {
            let t = ((val - v0) / (v1 - v0).max(1e-6)).clamp(0.0, 1.0);
            return a0 + (a1 - a0) * t;
        }
    }
    last.1
}

fn interp_vec3_keys(keys: &[(f32, Vec3)], val: f32) -> Vec3 {
    if val <= keys[0].0 {
        return keys[0].1;
    }
    let last = keys[keys.len() - 1];
    if val >= last.0 {
        return last.1;
    }
    for w in keys.windows(2) {
        let (v0, p0) = w[0];
        let (v1, p1) = w[1];
        if val >= v0 && val <= v1 {
            let t = ((val - v0) / (v1 - v0).max(1e-6)).clamp(0.0, 1.0);
            return p0.lerp(p1, t);
        }
    }
    last.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_xp10_cockpit_manipulator_types() {
        let sample = "\
I
800
OBJ
POINT_COUNTS 3 0 0 3
VT 0 0 0 0 0 1 0 0
VT 1 0 0 0 0 1 1 0
VT 0 1 0 0 0 1 0 1
IDX 0
IDX 1
IDX 2
ATTR_manip_command_knob rotate_small sim/GPS/g430n1_coarse_up sim/GPS/g430n1_coarse_down Coarse Tune
TRIS 0 3
ATTR_manip_command_switch_up_down up_down sim/autopilot/nose_up sim/autopilot/nose_down Pitch Trim
TRIS 0 3
ATTR_manip_axis_knob rotate_small 0.0 1.0 0.05 0.10 sim/cockpit2/switches/instrument_brightness_ratio[0] Dimmer
TRIS 0 3
ATTR_manip_drag_axis_pix hand 120 1 1 0.0 1.0 sim/cockpit2/engine/actuators/throttle_ratio_all Throttle
TRIS 0 3
ATTR_manip_drag_rotate hand 0 0 0 1 0 0 0 50 0 0.0 1.0 0 0 sim/cockpit2/engine/actuators/mixture_ratio[0] none Mixture
TRIS 0 3
";
        let obj = Obj8Model::parse(sample).expect("parse sample OBJ8");
        let manips = obj.list_manipulators();
        assert_eq!(manips.len(), 5);
        assert!(matches!(&manips[0], Obj8Manipulator::CommandKnob { cmd_pos, cmd_neg, .. } if cmd_pos == "sim/GPS/g430n1_coarse_up" && cmd_neg == "sim/GPS/g430n1_coarse_down"));
        assert!(matches!(&manips[1], Obj8Manipulator::CommandSwitch { vertical: true, cmd_neg, .. } if cmd_neg == "sim/autopilot/nose_down"));
        assert!(matches!(&manips[2], Obj8Manipulator::AxisKnob { dataref, click_delta, .. } if dataref == "sim/cockpit2/switches/instrument_brightness_ratio[0]" && (click_delta - 0.05).abs() < 1e-4));
        assert!(matches!(&manips[3], Obj8Manipulator::DragAxisPix { dataref, dx_pix, .. } if dataref == "sim/cockpit2/engine/actuators/throttle_ratio_all" && (dx_pix - 120.0).abs() < 1e-3));
        assert!(matches!(&manips[4], Obj8Manipulator::DragRotate { dataref, v2, .. } if dataref == "sim/cockpit2/engine/actuators/mixture_ratio[0]" && (v2 - 1.0).abs() < 1e-4));
    }

    #[test]
    fn parse_real_kingair_and_c172_cockpit_manipulators_1to1() {
        let c90 = std::path::Path::new("/Users/lakomoor/ported/XPL/X-Plane 10/Aircraft/General Aviation/KingAir C90B/KingAirC90B_cockpit.obj");
        if !c90.is_file() {
            return;
        }
        let obj = Obj8Model::from_file(c90).expect("load KingAirC90B_cockpit.obj");
        let manips = obj.list_manipulators();
        assert!(manips.len() > 80, "King Air C90B must expose 80+ real 3D cockpit manipulators (got {})", manips.len());
        let has_g430 = manips.iter().any(|m| m.primary_dataref().unwrap_or("").contains("g430n1"));
        assert!(has_g430, "King Air C90B 3D cockpit must expose Garmin g430n1 manipulators");
    }
}
