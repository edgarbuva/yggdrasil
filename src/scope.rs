use super::*;

pub fn options<V: 'static>(selected: Scope, select: fn(&mut V, Scope), cx: &Context<V>) -> Div {
    let t = theme::of(cx);
    let mut group = div().flex().flex_col().gap_2().text_sm().child(
        div()
            .font_weight(FontWeight::SEMIBOLD)
            .child("Contexto de memoria"),
    );
    for (value, hint) in [
        (
            Scope::Global,
            "Comparte consultas con las demás bóvedas globales de este equipo.",
        ),
        (
            Scope::Isolated,
            "Solo consulta sus propias notas. Las demás bóvedas tampoco podrán consultarlas.",
        ),
    ] {
        let active = selected == value;
        group = group.child(
            div()
                .id(value.label())
                .rounded(t.round(8.))
                .border_1()
                .border_color(if active { t.accent } else { t.line_strong })
                .bg(if active { t.accent_soft } else { t.raised })
                .p_3()
                .flex()
                .gap_3()
                .cursor_pointer()
                .hover(|s| s.border_color(t.accent_text))
                .child(
                    div()
                        .text_color(t.accent_text)
                        .child(if active { "●" } else { "○" }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(value.label()))
                        .child(div().mt_1().text_xs().text_color(t.muted).child(hint)),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    select(v, value);
                    cx.notify();
                })),
        );
    }
    group
}

pub fn badge(vault: &Vault, t: &theme::Theme) -> Div {
    let color = if vault.blocked() {
        t.danger
    } else if vault.pending() {
        t.accent_text
    } else {
        t.muted
    };
    div().text_xs().text_color(color).child(vault.label())
}
