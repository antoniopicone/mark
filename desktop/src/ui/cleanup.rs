//! Modal dialog for the Cleanup ("Pulizia") tool: explains what the scan does, shows the
//! analysis report (empty & duplicate notes), and lets the user act on the selected notes.

use rune::{El, ScrollSpec, col, el, icon, row, text};

use super::V;
use super::widgets::{BROOM, CLOSE_THIN, label, outline_button, primary_button};
use crate::app::App;
use crate::md;
use crate::theme::{self, mono, sans};

pub fn dialog(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let Some(report) = &v.s.cleanup_modal else { return el() };

    let total = report.total_flagged();
    let empty_n = report.empty.len();
    let dup_n = report.duplicates.len();
    let has_nested = report.has_nested();
    let title = l.t("cleanup.title");

    let head = row()
        .key("cleanup-head")
        .w_full()
        .center_y()
        .justify_between()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(&BROOM, 18.0).color(p.acc))
                .child(label(title, sans(16.0, 600.0), p.ink)),
        )
        .child(
            row()
                .key("cleanup-close")
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .label(l.t("ui.close"))
                .on_press(|s: &mut App| s.close_cleanup())
                .child(icon(&CLOSE_THIN, 10.0).color(p.mute).group_color(p.ink)),
        );

    let stat_box = |key: &str, caption: &str, value: usize, accent: bool| {
        col()
            .key(key)
            .grow(1.0)
            .min_w(0.0)
            .px(12.0)
            .py(10.0)
            .gap(2.0)
            .radius(8.0)
            .fill(if accent && value > 0 { p.soft } else { p.code })
            .child(label(value.to_string(), sans(18.0, 600.0), if accent && value > 0 { p.acc } else { p.ink }))
            .child(label(caption, mono(11.0, 400.0), p.mute))
    };

    let stats = row()
        .key("cleanup-stats")
        .w_full()
        .gap(8.0)
        .child(stat_box("st-scanned", l.t("cleanup.scanned"), report.scanned, false))
        .child(stat_box("st-empty", l.t("cleanup.empty"), empty_n, true))
        .child(stat_box("st-dup", l.t("cleanup.duplicates"), dup_n, true));

    let mut panel = col()
        .key("cleanup-dialog")
        .w(480.0)
        .padding(24.0)
        .gap(14.0)
        .radius(12.0)
        .fill(p.bg)
        .box_shadow(theme::settings_shadows()[0])
        .box_shadow(theme::settings_shadows()[1])
        .role("dialog")
        .label(title)
        .modal(true, |s: &mut App| s.close_cleanup())
        .child(head)
        .child(
            text(l.t("cleanup.explanation"))
                .font(sans(12.5, 400.0).lh(12.5 * 1.5))
                .color(p.ink2)
                .wrap(),
        )
        .child(stats);

    if report.skipped_locked > 0 {
        let skipped = match l {
            crate::i18n::Lang::It => format!(
                "{} {} protette da password escluse dall'analisi.",
                report.skipped_locked,
                if report.skipped_locked == 1 { "nota" } else { "note" }
            ),
            crate::i18n::Lang::En => format!(
                "{} password-protected {} skipped during analysis.",
                report.skipped_locked,
                if report.skipped_locked == 1 { "note" } else { "notes" }
            ),
        };
        panel = panel.child(text(skipped).font(mono(11.0, 400.0)).color(p.mute).wrap());
    }

    if total == 0 {
        panel = panel
            .child(
                row()
                    .key("cleanup-clean")
                    .w_full()
                    .px(12.0)
                    .py(12.0)
                    .radius(8.0)
                    .fill(p.code)
                    .child(text(l.t("cleanup.nothing_found")).font(sans(13.0, 400.0)).color(p.ink2).wrap()),
            )
            .child(
                row()
                    .w_full()
                    .mt(4.0)
                    .child(el().grow(1.0))
                    .child(primary_button(p, "cleanup-done", l.t("ui.close"), 32.0, 14.0, 13.0, |s, _| s.close_cleanup())),
            );
    } else {
        let mut list = col().key("cleanup-items").w_full().gap(4.0);
        for (i, path) in report.empty.iter().enumerate() {
            let dir = md::dir(path);
            let sub = if dir.is_empty() { String::new() } else { format!(" · {dir}") };
            list = list.child(
                row()
                    .key(format!("cl-e-{i}"))
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(6.0)
                    .fill(p.code)
                    .child(text(format!("{}{sub}", md::base(path))).font(sans(12.5, 500.0)).color(p.ink).truncate().grow(1.0).shrink().min_w(0.0))
                    .child(label(l.t("cleanup.tag_empty"), mono(10.5, 500.0), p.acc)),
            );
        }
        for (i, dup) in report.duplicates.iter().enumerate() {
            let dir = md::dir(&dup.path);
            let sub = if dir.is_empty() { String::new() } else { format!(" · {dir}") };
            let reason = match l {
                crate::i18n::Lang::It => format!("Duplicato di {}", md::base(&dup.original)),
                crate::i18n::Lang::En => format!("Duplicate of {}", md::base(&dup.original)),
            };
            list = list.child(
                row()
                    .key(format!("cl-d-{i}"))
                    .w_full()
                    .px(10.0)
                    .py(6.0)
                    .gap(8.0)
                    .center_y()
                    .radius(6.0)
                    .fill(p.code)
                    .child(text(format!("{}{sub}", md::base(&dup.path))).font(sans(12.5, 500.0)).color(p.ink).truncate().grow(1.0).shrink().min_w(0.0))
                    .child(text(reason).font(mono(10.5, 400.0)).color(p.mute).truncate().shrink()),
            );
        }

        let scroll = col()
            .key("cleanup-list-scroll")
            .w_full()
            .max_h(190.0)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(list);

        let selection_note = match l {
            crate::i18n::Lang::It => format!(
                "Le {total} {} selezionate nella sidebar sono quelle vuote e/o duplicate individuate: ora puoi eliminarle o spostarle dalla sidebar, oppure usare i pulsanti qui sotto.",
                if total == 1 { "nota" } else { "note" }
            ),
            crate::i18n::Lang::En => format!(
                "The {total} selected {} in the sidebar are the empty and/or duplicate notes found: you can now delete or move them from the sidebar, or use the actions below.",
                if total == 1 { "note" } else { "notes" }
            ),
        };

        let mut footer = row().key("cleanup-footer").w_full().gap(8.0).mt(4.0).center_y();
        let del_lbl = match l {
            crate::i18n::Lang::It => format!("Elimina ({total})"),
            crate::i18n::Lang::En => format!("Delete ({total})"),
        };
        footer = footer.child(
            row()
                .key("cleanup-delete")
                .h(32.0)
                .px(12.0)
                .center()
                .radius(7.0)
                .border(1.0, p.err.alpha(0.55))
                .border_layout()
                .hover(p.hover)
                .role("button")
                .label(del_lbl.clone())
                .on_press(|s: &mut App| {
                    s.ask_delete_selected();
                })
                .child(label(del_lbl, sans(12.5, 500.0), p.err)),
        );
        if has_nested {
            footer = footer.child(outline_button(p, "cleanup-move-root", l.t("cleanup.move_root"), 32.0, |s, tx| {
                s.move_selected_to_root(tx);
                s.close_cleanup();
            }));
        }
        footer = footer
            .child(el().grow(1.0))
            .child(primary_button(p, "cleanup-show", l.t("cleanup.show_selected"), 32.0, 14.0, 12.5, |s, _| {
                s.close_cleanup();
            }));

        panel = panel
            .child(scroll)
            .child(
                text(selection_note)
                    .font(sans(12.5, 400.0).lh(12.5 * 1.45))
                    .color(p.mute)
                    .wrap(),
            )
            .child(footer);
    }

    el().key("cleanup-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(60)
        .fill(p.scrim_settings)
        .center()
        .child(panel)
}
