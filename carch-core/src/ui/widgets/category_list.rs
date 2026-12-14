use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, List, ListItem, Paragraph};

use crate::ui::state::{App, FocusedPanel};
use crate::ui::widgets::paint_rounded_highlight;

pub fn render_category_list(f: &mut Frame, app: &mut App, area: Rect) {
    let is_focused = app.focused_panel == FocusedPanel::Categories;
    let border_color = if is_focused { app.theme.primary } else { Color::Gray };
    let border_modifier = if is_focused { Modifier::BOLD } else { Modifier::empty() };

    let title = Span::styled(" Categories ", Style::default().fg(app.theme.accent));

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color).add_modifier(border_modifier))
        .title(title);

    if app.categories.items.is_empty() {
        let inner = block.inner(area);
        f.render_widget(block, area);
        let message = if crate::distro::is_supported(&app.distro) {
            "No categories found".to_string()
        } else {
            format!("No modules support {}", app.distro)
        };
        let empty = Paragraph::new(message)
            .style(Style::default().fg(Color::Gray))
            .alignment(Alignment::Center);
        f.render_widget(empty, inner);
        return;
    }

    let items: Vec<ListItem> = app
        .categories
        .items
        .iter()
        .map(|category_name| {
            let selected_in_category = app.all_scripts.get(category_name).map_or(0, |scripts| {
                scripts.iter().filter(|item| app.is_script_selected(&item.path)).count()
            });

            if selected_in_category > 0 {
                let label = format!(" {category_name} (\u{2713} {selected_in_category})");
                let line = Line::from(Span::styled(
                    label,
                    Style::default().fg(app.theme.success).add_modifier(Modifier::BOLD),
                ));
                ListItem::new(line)
            } else {
                let text_color = if is_focused { app.theme.foreground } else { Color::Gray };
                let label = format!(" {category_name}");
                let line = Line::from(Span::styled(label, Style::default().fg(text_color)));
                ListItem::new(line)
            }
        })
        .collect();
    let list = List::new(items).block(block).highlight_style(
        Style::default()
            .bg(app.theme.primary)
            .fg(app.theme.background)
            .add_modifier(Modifier::BOLD),
    );
    f.render_stateful_widget(list, area, &mut app.categories.state);
    paint_rounded_highlight(f, area, &app.categories.state, app.theme.primary);
}
