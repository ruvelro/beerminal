//! Tests of the settings panel.

use super::*;
use beerminal_core::keys::Modifiers;

fn press(key: Key) -> KeyPress {
    let text = match key {
        Key::Char(ch) => Some(ch.to_string()),
        Key::Named(_) => None,
    };
    KeyPress { key, modifiers: Modifiers::NONE, text }
}

fn named(panel: &mut SettingsPanel, key: NamedKey, config: &Config) -> SettingsAction {
    panel.key(&press(Key::Named(key)), config)
}

fn at(key: &str) -> SettingsPanel {
    let selected = rows()
        .iter()
        .position(|row| matches!(row, Row::Setting(setting) if setting.key == key))
        .unwrap();
    SettingsPanel { selected, ..SettingsPanel::default() }
}

fn key_row() -> SettingsPanel {
    let selected = rows().iter().position(|row| *row == Row::ApiKey).unwrap();
    SettingsPanel { selected, ..SettingsPanel::default() }
}

#[test]
fn every_setting_has_a_label_and_a_value() {
    let config = Config::default();
    for setting in SETTINGS {
        assert!(!text::label(setting.key).is_empty(), "{}", setting.key);
        assert!(text::label(setting.key).chars().count() < LABEL_WIDTH, "{}", setting.key);
        assert!(config.value_of(setting.key).is_some(), "{}", setting.key);
    }
}

#[test]
fn flags_toggle_and_choices_cycle_on_enter() {
    let config = Config::default();
    let action = named(&mut at("bell.sound"), NamedKey::Enter, &config);
    let expected = Some(ConfigValue::Flag(false));
    assert_eq!(action, SettingsAction::Save { key: "bell.sound", value: expected });

    let action = named(&mut at("ai.provider"), NamedKey::Enter, &config);
    let expected = Some(ConfigValue::Text("anthropic".to_owned()));
    assert_eq!(action, SettingsAction::Save { key: "ai.provider", value: expected });
}

#[test]
fn numbers_are_typed_and_checked() {
    let config = Config::default();
    let mut panel = at("font.size");
    assert_eq!(named(&mut panel, NamedKey::Enter, &config), SettingsAction::Stay);
    assert!(panel.lines(&config).iter().any(|line| line.text.ends_with("14▏")));
    named(&mut panel, NamedKey::Backspace, &config);
    panel.insert("4,5");
    let action = named(&mut panel, NamedKey::Enter, &config);
    let expected = Some(ConfigValue::Number(14.5));
    assert_eq!(action, SettingsAction::Save { key: "font.size", value: expected });

    named(&mut panel, NamedKey::Enter, &config);
    panel.insert("x");
    assert_eq!(named(&mut panel, NamedKey::Enter, &config), SettingsAction::Stay);
    assert_eq!(panel.lines(&config).last().unwrap().text, text::NOT_A_NUMBER);
}

#[test]
fn an_emptied_optional_setting_goes_back_to_its_default() {
    let config = Config { ai_model: Some("m".to_owned()), ..Config::default() };
    let mut panel = at("ai.model");
    named(&mut panel, NamedKey::Enter, &config);
    named(&mut panel, NamedKey::Backspace, &config);
    let action = named(&mut panel, NamedKey::Enter, &config);
    assert_eq!(action, SettingsAction::Save { key: "ai.model", value: None });

    let mut panel = at("font.family");
    named(&mut panel, NamedKey::Enter, &config);
    (0..5).for_each(|_| drop(named(&mut panel, NamedKey::Backspace, &config)));
    assert_eq!(named(&mut panel, NamedKey::Enter, &config), SettingsAction::Stay);
}

#[test]
fn the_key_is_typed_hidden_and_only_for_providers_that_use_one() {
    let mut panel = key_row();
    assert_eq!(named(&mut panel, NamedKey::Enter, &Config::default()), SettingsAction::Stay);
    assert_eq!(panel.lines(&Config::default()).last().unwrap().text, text::KEY_NOT_NEEDED);

    let config = Config {
        ai_provider: beerminal_core::config::AiProviderKind::Anthropic,
        ..Config::default()
    };
    named(&mut panel, NamedKey::Enter, &config);
    panel.insert("sk-secreta");
    let shown = panel.lines(&config);
    assert!(shown.iter().all(|line| !line.text.contains("sk-secreta")));
    assert!(shown.iter().any(|line| line.text.ends_with("••••••••••▏")));
    let action = named(&mut panel, NamedKey::Enter, &config);
    assert_eq!(action, SettingsAction::StoreKey("sk-secreta".to_owned()));
}

#[test]
fn the_account_row_signs_in_and_out_only_where_there_is_a_sign_in() {
    let config = Config::default();
    let selected = rows().iter().position(|row| *row == Row::Account).unwrap();
    let mut panel = SettingsPanel { selected, ..SettingsPanel::default() };
    assert_eq!(named(&mut panel, NamedKey::Enter, &config), SettingsAction::Stay);
    assert_eq!(panel.lines(&config).last().unwrap().text, text::NO_SIGN_IN);
    assert_eq!(named(&mut panel, NamedKey::Backspace, &config), SettingsAction::Stay);

    panel.account = Some("sin sesión (Continue with ChatGPT)".to_owned());
    assert!(panel
        .lines(&config)
        .iter()
        .any(|line| line.text.ends_with("sin sesión (Continue with ChatGPT)")));
    panel.status = None;
    assert_eq!(panel.lines(&config).last().unwrap().text, text::ACCOUNT_HINT);
    assert_eq!(named(&mut panel, NamedKey::Enter, &config), SettingsAction::SignIn);
    assert_eq!(named(&mut panel, NamedKey::Backspace, &config), SettingsAction::SignOut);
}

#[test]
fn escape_cancels_the_edit_first_and_then_closes() {
    let config = Config::default();
    let mut panel = at("font.family");
    named(&mut panel, NamedKey::Enter, &config);
    assert_eq!(named(&mut panel, NamedKey::Escape, &config), SettingsAction::Stay);
    assert_eq!(named(&mut panel, NamedKey::Escape, &config), SettingsAction::Close);
}

#[test]
fn the_selection_stays_inside_the_list_and_in_view() {
    let config = Config::default();
    let mut panel = SettingsPanel::default();
    named(&mut panel, NamedKey::Up, &config);
    assert_eq!(panel.selected, 0);
    (0..100).for_each(|_| drop(named(&mut panel, NamedKey::Down, &config)));
    assert_eq!(panel.selected, rows().len() - 1);
    let lines = panel.lines(&config);
    assert_eq!(lines.len(), MAX_VISIBLE + 2);
    assert!(lines[MAX_VISIBLE].selected, "the last row is the last one shown");
}

#[test]
fn settings_are_listed_under_their_sections_and_tab_goes_to_the_next_one() {
    let config = Config::default();
    let mut panel = SettingsPanel::default();
    let lines = panel.lines(&config);
    assert_eq!(lines[1].text, "Texto y espaciado");
    assert!(lines[2].selected && lines[2].text.starts_with("  Fuente"), "{}", lines[2].text);
    assert!(lines.iter().any(|line| line.text == "Aspecto" && !line.selected));

    named(&mut panel, NamedKey::Tab, &config);
    assert_eq!(panel.selected, at("window.padding").selected);
    // After the last section, back to the first.
    (0..20).for_each(|_| {
        if rows()[panel.selected].section() != text::AI_SECTION {
            named(&mut panel, NamedKey::Tab, &config);
        }
    });
    assert_eq!(rows()[panel.selected].section(), text::AI_SECTION);
    named(&mut panel, NamedKey::Tab, &config);
    assert_eq!(panel.selected, 0);
}

#[test]
fn each_section_is_listed_once() {
    let sections: Vec<&str> = rows().iter().map(|row| row.section()).collect();
    let mut once = sections.clone();
    once.dedup();
    let mut sorted = once.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(once.len(), sorted.len(), "a section is split: {once:?}");
}
