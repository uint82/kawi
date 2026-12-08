use super::*;

fn item(icon: Option<Icon>) -> PickerLine<'static> {
    PickerLine {
        icon,
        primary: "main.rs",
        detail: None,
        deprecated: false,
    }
}

fn surface(theme: &Theme) -> Surface {
    Surface::new(16, 1, theme.base.foreground, theme.base.background)
}

#[test]
fn icon_sits_before_the_primary_text() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, false).unwrap();
    assert_eq!(out.cell(0, 0).expect("icon").text(), icon.glyph);
    assert_eq!(out.cell(1, 0).expect("gap").text(), " ");
    assert_eq!(out.cell(2, 0).expect("primary").text(), "m");
}

#[test]
fn icon_uses_its_brand_color() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, false).unwrap();
    assert_eq!(
        out.cell(0, 0).expect("icon").style().foreground(),
        icon.color.expect("brand color")
    );
}

#[test]
fn selected_icon_uses_the_selection_color() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    let icon = icons::for_file("main.rs");
    draw_result(&mut out, &theme, &item(Some(icon)), 16, true).unwrap();
    assert_eq!(
        out.cell(0, 0).expect("icon").style().foreground(),
        theme.selection.foreground
    );
}

#[test]
fn missing_icon_starts_with_the_primary_text() {
    let theme = Theme::default();
    let mut out = surface(&theme);
    draw_result(&mut out, &theme, &item(None), 16, false).unwrap();
    assert_eq!(out.cell(0, 0).expect("primary").text(), "m");
}
