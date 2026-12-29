//! Opaque dark surfaces keep text contrast independent of the back buffer.
use imgui::StyleColor;

pub type Color = [f32; 4];

const fn rgb(value: u32) -> Color {
    [
        ((value >> 16) & 255) as f32 / 255.,
        ((value >> 8) & 255) as f32 / 255.,
        (value & 255) as f32 / 255.,
        1.,
    ]
}

pub const ACCENT: Color = rgb(0x62e1c4);
pub const MUTED: Color = rgb(0xa7bbcd);
pub const PANEL: Color = rgb(0x142232);
pub const RULE: Color = rgb(0x31465a);
pub const BLUE_TEAM: Color = rgb(0x86c6ff);
pub const RED_TEAM: Color = rgb(0xff9c92);
pub const FRIEND: Color = rgb(0xffd48a);
pub const WIN: Color = rgb(0x6fe3b6);
pub const LOSS: Color = rgb(0xff978f);
pub const STATUS: Color = rgb(0xd3e2ef);
pub const STATUS_SUCCESS: Color = WIN;
pub const STATUS_ERROR: Color = LOSS;
pub const PENDING: Color = rgb(0xffcf7c);

pub fn apply(s: &mut imgui::Style) {
    use StyleColor::*;
    s.use_dark_colors();
    for (slot, color) in [
        (Text, rgb(0xe7f0f8)),
        (TextDisabled, MUTED),
        (WindowBg, rgb(0x0d1722)),
        (ChildBg, [0.; 4]),
        (PopupBg, rgb(0x182939)),
        (Border, RULE),
        (BorderShadow, [0.; 4]),
        (FrameBg, rgb(0x192b3c)),
        (FrameBgHovered, rgb(0x253f53)),
        (FrameBgActive, rgb(0x2b5266)),
        (TitleBg, PANEL),
        (TitleBgActive, rgb(0x204353)),
        (TitleBgCollapsed, PANEL),
        (MenuBarBg, PANEL),
        (ScrollbarBg, rgb(0x101d2a)),
        (ScrollbarGrab, rgb(0x415c72)),
        (ScrollbarGrabHovered, rgb(0x59768c)),
        (ScrollbarGrabActive, ACCENT),
        (CheckMark, rgb(0xc6fff2)),
        (SliderGrab, rgb(0x5cafaa)),
        (SliderGrabActive, ACCENT),
        (Button, rgb(0x253c50)),
        (ButtonHovered, rgb(0x31536a)),
        (ButtonActive, rgb(0x22635f)),
        (Header, rgb(0x1b4b50)),
        (HeaderHovered, rgb(0x285766)),
        (HeaderActive, rgb(0x255e61)),
        (Separator, RULE),
        (SeparatorHovered, BLUE_TEAM),
        (SeparatorActive, ACCENT),
        (ResizeGrip, RULE),
        (ResizeGripHovered, BLUE_TEAM),
        (ResizeGripActive, ACCENT),
        (Tab, PANEL),
        (TabHovered, rgb(0x285766)),
        (TabActive, rgb(0x1c5659)),
        (TabUnfocused, PANEL),
        (TabUnfocusedActive, rgb(0x204353)),
        (TableHeaderBg, rgb(0x203549)),
        (TableBorderStrong, RULE),
        (TableBorderLight, rgb(0x213446)),
        (TableRowBg, PANEL),
        (TableRowBgAlt, rgb(0x192a3b)),
        (TextSelectedBg, [0.16, 0.57, 0.62, 0.60]),
        (NavHighlight, ACCENT),
        (NavWindowingHighlight, ACCENT),
        (NavWindowingDimBg, [0.02, 0.05, 0.09, 0.55]),
        (ModalWindowDimBg, [0.02, 0.05, 0.09, 0.77]),
    ] {
        s.colors[slot as usize] = color;
    }
}
