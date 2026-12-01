//! Final session summary presentation.

use super::{centered, item_spans, panel, playing::draw_message_lines};
use crate::tui::{RenderView, theme::Theme};
use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

/// Draws expedition results above the scrollable session history.
pub fn draw(frame: &mut Frame, view: &RenderView<'_>, theme: &Theme) {
    let area = frame.area();
    let lines = recap_lines(view, theme);
    let width = area.width.min(86);
    let inner_width = usize::from(width.saturating_sub(2)).max(1);
    let recap_rows = lines
        .iter()
        .map(|line| line.width().div_ceil(inner_width).max(1))
        .sum::<usize>();
    let wraps = recap_rows > lines.len();
    let recap_height = u16::try_from(recap_rows.saturating_add(2)).unwrap_or(u16::MAX);
    let line_count = view
        .messages
        .iter()
        .map(|message| message.lines().count())
        .sum::<usize>();
    let offset = view.history_offset.min(line_count.saturating_sub(1));
    let history = view
        .messages
        .iter()
        .rev()
        .flat_map(|message| message.lines().rev())
        .skip(offset);
    let summary_area = if view.messages.is_empty() {
        area
    } else {
        let log_height = if area.height >= 8 {
            area.height.saturating_sub(recap_height).clamp(3, 7)
        } else {
            // Preserve at least a readable history line before the summary.
            area.height
        };
        let [summary, log] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(log_height)]).areas(area);
        draw_message_lines(frame, log, history, view.messages.is_empty(), theme);
        summary
    };
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .style(theme.text)
            .block(panel(" Expedition results ", theme)),
        centered(
            summary_area,
            width,
            if wraps {
                summary_area.height
            } else {
                recap_height
            },
        ),
    );
}

fn recap_lines<'a>(view: &RenderView<'a>, theme: &Theme) -> Vec<Line<'a>> {
    let stats = view.session_stats;
    let (turns, fuel) = view.status.turns_and_fuel.map_or_else(
        || ("--".to_owned(), "--".to_owned()),
        |(turns, fuel)| (turns.to_string(), format!("{fuel}/200")),
    );
    let depth = view
        .final_depth
        .map_or_else(|| "--".to_owned(), |depth| depth.to_string());
    let distance = view.game_over_details.map_or_else(
        || "--".to_owned(),
        |details| match details.steps_to_stairs {
            Some(1) => "1 step".to_owned(),
            Some(steps) => format!("{steps} steps"),
            None => "Unreachable".to_owned(),
        },
    );
    let mut lines = vec![
        Line::from("GAME OVER").style(theme.danger).centered(),
        Line::from(view.outcome.unwrap_or("The expedition has ended.")).centered(),
        Line::from(format!("Final depth: {depth} · Turns survived: {turns}")),
        Line::from(format!(
            "Enemies slain: {} · Items acquired: {}",
            stats.enemies_slain, stats.items_acquired,
        )),
        Line::from(format!("Distance to next staircase: {distance}")),
        Line::from(format!("Lamp fuel remaining: {fuel}")),
    ];
    if let Some(details) = view.game_over_details {
        lines.push(Line::from(format!(
            "Unused supplies: Fuel canisters {} · Health potions {}",
            details.fuel_canisters, details.health_potions,
        )));
    }
    for slot in ["Weapon", "Armor"] {
        let label = view
            .inventory
            .iter()
            .find(|entry| entry.equipped && entry.category == slot)
            .map_or("None", |entry| entry.name);
        let mut spans = vec![Span::raw(format!("{slot}: "))];
        spans.extend(item_spans(label, theme.text));
        lines.push(Line::from(spans));
    }
    lines.extend([
        Line::from(format!(
            "Refuels: {} · Turns without fuel: {}",
            stats.lamp_refuels, stats.turns_without_fuel,
        )),
        Line::from(format!(
            "Potions used: {} · HP restored: {}",
            stats.potions_used, stats.hp_restored,
        )),
        Line::from(format!(
            "Kills by type: Goblin {} · Ghost {} · Slime {}",
            stats.kills_by_species.goblins,
            stats.kills_by_species.ghosts,
            stats.kills_by_species.slimes,
        )),
        Line::from(format!("Damage dealt: {}", stats.damage_dealt)),
        Line::from(format!(
            "HP lost: {} to attacks · {} to status effects",
            stats.hp_lost_to_attacks, stats.hp_lost_to_effects,
        )),
    ]);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        game::{EnemyKills, GameOverDetails, SessionStats, screen::Screen},
        tui::{
            InventoryEntry, StatusView,
            tests::{draw_screen, text},
        },
    };

    #[test]
    fn scrolling_reaches_every_multiline_history_line_on_short_terminals() {
        let messages = ["oldest\nsecond", "third", "newest"];
        for (offset, expected) in [
            (0, "newest"),
            (1, "third"),
            (2, "second"),
            (3, "oldest"),
            (usize::MAX, "oldest"),
        ] {
            let view = RenderView {
                history_offset: offset,
                messages: &messages,
                help: "up: older down: newer pageup: older page pagedown: newer page enter: menu",
                ..Default::default()
            };
            let output = text(&draw_screen(20, 4, Screen::GameOver, &view));
            assert!(output.contains(expected), "offset {offset}: {output}");
        }
    }

    #[test]
    fn scrolling_preserves_blank_history_lines() {
        let messages = ["oldest\n\nnewest"];
        let view = RenderView {
            messages: &messages,
            history_offset: 1,
            ..Default::default()
        };
        // A one-line history viewport should show the blank line itself.
        let output = text(&draw_screen(20, 3, Screen::GameOver, &view));
        assert!(!output.contains("oldest"));
        assert!(!output.contains("newest"));
        let output = text(&draw_screen(20, 4, Screen::GameOver, &view));
        assert!(output.contains("oldest"));
        assert!(!output.contains("newest"));
    }

    #[test]
    fn results_show_the_full_recap_above_the_lethal_message() {
        let view = RenderView {
            outcome: Some("You were defeated by Slime."),
            final_depth: Some(3),
            game_over_details: Some(GameOverDetails {
                steps_to_stairs: Some(14),
                fuel_canisters: 1,
                health_potions: 2,
            }),
            session_stats: SessionStats {
                enemies_slain: 6,
                items_acquired: 8,
                kills_by_species: EnemyKills {
                    goblins: 1,
                    ghosts: 2,
                    slimes: 3,
                },
                damage_dealt: 108,
                hp_lost_to_attacks: 40,
                hp_lost_to_effects: 9,
                lamp_refuels: 2,
                turns_without_fuel: 6,
                potions_used: 1,
                hp_restored: 9,
            },
            status: StatusView {
                turns_and_fuel: Some((407, 0)),
                ..Default::default()
            },
            inventory: &[
                InventoryEntry {
                    name: "Carried shovel",
                    category: "Weapon",
                    key: None,
                    equipped: false,
                },
                InventoryEntry {
                    name: "Pickaxe (2d4 Bleed)",
                    category: "Weapon",
                    key: None,
                    equipped: true,
                },
                InventoryEntry {
                    name: "Iron Helmet",
                    category: "Armor",
                    key: None,
                    equipped: true,
                },
            ],
            messages: &[
                "Slime hits you for 1 damage.",
                "You were defeated by Slime.",
            ],
            ..Default::default()
        };
        let output = text(&draw_screen(80, 24, Screen::GameOver, &view));
        for expected in [
            "GAME OVER",
            "Final depth: 3",
            "Turns survived: 407",
            "Enemies slain: 6 · Items acquired: 8",
            "Distance to next staircase: 14 steps",
            "Lamp fuel remaining: 0/200",
            "Unused supplies: Fuel canisters 1 · Health potions 2",
            "Weapon: Pickaxe (2d4 Bleed)",
            "Armor: Iron Helmet",
            "Refuels: 2 · Turns without fuel: 6",
            "Potions used: 1 · HP restored: 9",
            "Kills by type: Goblin 1 · Ghost 2 · Slime 3",
            "Damage dealt: 108",
            "HP lost: 40 to attacks · 9 to status effects",
            "Slime hits you for 1 damage.",
            "You were defeated by Slime.",
        ] {
            assert!(output.contains(expected), "missing {expected}: {output}");
        }
        assert!(!output.contains("Carried shovel"));
        assert!(output.find("HP lost:") < output.find("Slime hits you"));
        let narrow = text(&draw_screen(40, 24, Screen::GameOver, &view));
        assert!(
            narrow.contains("HP lost:") && narrow.contains("effects"),
            "{narrow}"
        );
        assert!(narrow.contains("Slime hits you for 1 damage."), "{narrow}");
        for (width, height) in [(0, 0), (1, 1), (10, 4), (30, 10)] {
            draw_screen(width, height, Screen::GameOver, &view);
        }
    }
}
