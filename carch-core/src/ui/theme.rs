use ratatui::style::Color;

#[derive(Debug, Clone)]
pub struct Theme {
    pub name:       String,
    pub background: Color,
    pub foreground: Color,
    pub primary:    Color,
    pub secondary:  Color,
    pub accent:     Color,
    pub success:    Color,
    pub warning:    Color,
    pub error:      Color,
}

impl Theme {
    pub fn catppuccin_mocha() -> Self {
        Self {
            name:       "Catppuccin Mocha".to_string(),
            background: Color::Rgb(30, 30, 46),
            foreground: Color::Rgb(205, 214, 244),
            primary:    Color::Rgb(137, 180, 250),
            secondary:  Color::Rgb(173, 216, 190),
            accent:     Color::Rgb(243, 139, 168),
            success:    Color::Rgb(166, 227, 161),
            warning:    Color::Rgb(250, 179, 135),
            error:      Color::Rgb(243, 139, 168),
        }
    }

    pub fn dracula() -> Self {
        Self {
            name:       "Dracula".to_string(),
            background: Color::Rgb(40, 42, 54),
            foreground: Color::Rgb(248, 248, 242),
            primary:    Color::Rgb(189, 147, 249),
            secondary:  Color::Rgb(139, 233, 253),
            accent:     Color::Rgb(255, 121, 198),
            success:    Color::Rgb(80, 250, 123),
            warning:    Color::Rgb(241, 250, 140),
            error:      Color::Rgb(255, 85, 85),
        }
    }

    pub fn gruvbox() -> Self {
        Self {
            name:       "Gruvbox".to_string(),
            background: Color::Rgb(40, 40, 40),
            foreground: Color::Rgb(235, 219, 178),
            primary:    Color::Rgb(250, 189, 47),
            secondary:  Color::Rgb(184, 187, 38),
            accent:     Color::Rgb(211, 134, 155),
            success:    Color::Rgb(184, 187, 38),
            warning:    Color::Rgb(254, 128, 25),
            error:      Color::Rgb(204, 36, 29),
        }
    }

    pub fn nord() -> Self {
        Self {
            name:       "Nord".to_string(),
            background: Color::Rgb(46, 52, 64),
            foreground: Color::Rgb(236, 239, 244),
            primary:    Color::Rgb(136, 192, 208),
            secondary:  Color::Rgb(143, 188, 187),
            accent:     Color::Rgb(180, 142, 173),
            success:    Color::Rgb(163, 190, 140),
            warning:    Color::Rgb(235, 203, 139),
            error:      Color::Rgb(191, 97, 106),
        }
    }

    pub fn rose_pine() -> Self {
        Self {
            name:       "Rosé Pine".to_string(),
            background: Color::Rgb(25, 23, 36),
            foreground: Color::Rgb(224, 222, 244),
            primary:    Color::Rgb(196, 167, 231),
            secondary:  Color::Rgb(156, 207, 216),
            accent:     Color::Rgb(235, 188, 186),
            success:    Color::Rgb(49, 116, 143),
            warning:    Color::Rgb(246, 193, 119),
            error:      Color::Rgb(235, 111, 146),
        }
    }

    pub fn everforest() -> Self {
        Self {
            name:       "Everforest".to_string(),
            background: Color::Rgb(45, 53, 59),
            foreground: Color::Rgb(211, 198, 170),
            primary:    Color::Rgb(167, 192, 128),
            secondary:  Color::Rgb(127, 187, 179),
            accent:     Color::Rgb(214, 153, 182),
            success:    Color::Rgb(167, 192, 128),
            warning:    Color::Rgb(230, 152, 117),
            error:      Color::Rgb(230, 126, 128),
        }
    }

    pub fn light() -> Self {
        Self {
            name:       "Light".to_string(),
            background: Color::Rgb(246, 246, 244),
            foreground: Color::Rgb(27, 27, 31),
            primary:    Color::Rgb(63, 91, 158),
            secondary:  Color::Rgb(94, 110, 126),
            accent:     Color::Rgb(124, 82, 144),
            success:    Color::Rgb(46, 125, 79),
            warning:    Color::Rgb(138, 90, 0),
            error:      Color::Rgb(179, 38, 30),
        }
    }

    pub fn plain_dark() -> Self {
        Self {
            name:       "Plain dark".to_string(),
            background: Color::Rgb(0, 0, 0),
            foreground: Color::Rgb(230, 230, 230),
            primary:    Color::Rgb(90, 90, 90),
            secondary:  Color::Rgb(122, 122, 122),
            accent:     Color::Rgb(200, 200, 200),
            success:    Color::Rgb(95, 138, 95),
            warning:    Color::Rgb(176, 138, 64),
            error:      Color::Rgb(176, 90, 90),
        }
    }

    pub fn warm_reading() -> Self {
        Self {
            name:       "Warm reading".to_string(),
            background: Color::Rgb(243, 233, 214),
            foreground: Color::Rgb(74, 58, 42),
            primary:    Color::Rgb(156, 90, 50),
            secondary:  Color::Rgb(131, 112, 90),
            accent:     Color::Rgb(142, 84, 106),
            success:    Color::Rgb(91, 122, 74),
            warning:    Color::Rgb(154, 106, 30),
            error:      Color::Rgb(176, 74, 58),
        }
    }

    pub fn from_name(name: &str) -> Self {
        match name {
            "dracula" => Self::dracula(),
            "everforest" => Self::everforest(),
            "gruvbox" => Self::gruvbox(),
            "light" => Self::light(),
            "nord" => Self::nord(),
            "plain-dark" => Self::plain_dark(),
            "rose-pine" => Self::rose_pine(),
            "warm-reading" => Self::warm_reading(),
            _ => Self::catppuccin_mocha(),
        }
    }
}

pub fn display_name(name: &str) -> &str {
    match name {
        "catppuccin-mocha" => "Catppuccin Mocha",
        "dracula" => "Dracula",
        "everforest" => "Everforest",
        "gruvbox" => "Gruvbox",
        "light" => "Light",
        "nord" => "Nord",
        "plain-dark" => "Plain dark",
        "rose-pine" => "Rosé Pine",
        "warm-reading" => "Warm reading",
        _ => name,
    }
}
