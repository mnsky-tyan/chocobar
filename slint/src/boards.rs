use slint::{Color, ModelRc, SharedString, VecModel};

use crate::core_ffi::{self, SVG_DIAMOND, SVG_GAUGE, cfg_str};
use crate::extra_cfg::ExtraCfg;
use crate::format::{
    MONTH_NAMES, app_dot_color, blend_rgb, donut_arc_commands, fmt_hms, fmt_hms_local_ms,
    fmt_reset_countdown, fmt_tokens, key_color, local_date_for_days_back, parse_hex_color,
    resolve_font_family, rgb_color,
};
use crate::{
    HeatCellData, MonthLabelData, StatCardData, SubsBoardWindow, SubsPanelView, SubsWinView,
    TableRowData, TokenDashWindow,
};

const HM_WEEKS: i32 = 26;

struct Palette {
    bg: (u8, u8, u8),
    card_bg: (u8, u8, u8),
    head_bg: (u8, u8, u8),
    zebra_bg: (u8, u8, u8),
    bar_start: (u8, u8, u8),
    bar_end: (u8, u8, u8),
    border: (u8, u8, u8),
    fg: (u8, u8, u8),
    fg_dim: (u8, u8, u8),
    pink: (u8, u8, u8),
    pink_deep: (u8, u8, u8),
    warn: (u8, u8, u8),
    good: (u8, u8, u8),
    yellow: (u8, u8, u8),
    icon: (u8, u8, u8),
    ramp: [(u8, u8, u8); 5],
    font_family: String,
}

fn load_palette() -> Palette {
    let bg = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK_BG), (0xFE, 0xF7, 0xF9));
    let pink = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK), (0xF0, 0xDE, 0xE4));
    let pink_deep = parse_hex_color(
        &core_ffi::cfg_string(cfg_str::PINK_DEEP),
        (0xD4, 0x93, 0xAA),
    );
    let divider = parse_hex_color(&core_ffi::cfg_string(cfg_str::DIVIDER), (0xD9, 0xCC, 0xB2));
    let fg = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG), (0x08, 0x08, 0x08));
    let fg_dim = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG_DIM), (0x5A, 0x52, 0x45));
    let warn = parse_hex_color(&core_ffi::cfg_string(cfg_str::WARN), (0xA0, 0x00, 0x00));
    let good = parse_hex_color(&core_ffi::cfg_string(cfg_str::GOOD), (0x00, 0x64, 0x00));
    let yellow = parse_hex_color(&core_ffi::cfg_string(cfg_str::YELLOW), (0xD8, 0xC7, 0x7A));
    let icon_hex = core_ffi::cfg_string(cfg_str::ICON_COLOR);
    let icon = if icon_hex.trim().is_empty() {
        pink_deep
    } else {
        parse_hex_color(&icon_hex, pink_deep)
    };
    let defaults = [
        (0xF1, 0xEC, 0xD8),
        (0xF6, 0xD8, 0xE0),
        (0xEF, 0xB7, 0xC7),
        (0xE2, 0x8F, 0xB0),
        (0xC9, 0x5E, 0x8F),
    ];
    let ramp = std::array::from_fn(|i| {
        parse_hex_color(
            &core_ffi::cfg_string(cfg_str::HEAT_0 + i as i32),
            defaults[i],
        )
    });
    // Exact Windows dashResolveTheme() formulas from native/src/p_ui.c:1653-1655 & 1807-1808.
    let card_bg = blend_rgb(bg, (255, 255, 255), 64);
    let head_bg = blend_rgb(card_bg, (255, 255, 255), 64);
    let zebra_bg = blend_rgb(card_bg, bg, 128);
    let bar_start = blend_rgb(card_bg, pink, 90);
    let bar_end = blend_rgb(card_bg, pink_deep, 90);
    let font_family = resolve_font_family(&core_ffi::cfg_string(cfg_str::FONT_FAMILY));

    Palette {
        bg,
        card_bg,
        head_bg,
        zebra_bg,
        bar_start,
        bar_end,
        border: divider,
        fg,
        fg_dim,
        pink,
        pink_deep,
        warn,
        good,
        yellow,
        icon,
        ramp,
        font_family,
    }
}

struct AggRow {
    label: String,
    sum: i64,
    in_tok: i64,
    out_tok: i64,
    cache_r: i64,
    cache_w: i64,
    reqs: i32,
    dot: (u8, u8, u8),
}

fn to_table_rows(
    mut rows: Vec<AggRow>,
    limit: Option<usize>,
) -> (Vec<TableRowData>, usize, bool, bool) {
    rows.sort_by(|a, b| b.sum.cmp(&a.sum).then_with(|| a.label.cmp(&b.label)));
    let total = rows.len();
    let max_sum = rows.first().map(|r| r.sum.max(1)).unwrap_or(1);
    let cap = limit.unwrap_or(total);
    let overflow = total.saturating_sub(cap);
    let slice: Vec<AggRow> = rows.into_iter().take(cap).collect();
    let has_cr = slice.iter().any(|r| r.cache_r > 0);
    let has_cw = slice.iter().any(|r| r.cache_w > 0);
    let view = slice
        .into_iter()
        .map(|r| TableRowData {
            label: SharedString::from(r.label),
            dot_color: rgb_color(r.dot, 255),
            bar_frac: (r.sum.max(0) as f32) / (max_sum as f32),
            input_str: SharedString::from(fmt_tokens(r.in_tok)),
            output_str: SharedString::from(fmt_tokens(r.out_tok)),
            cache_r_str: SharedString::from(fmt_tokens(r.cache_r)),
            cache_w_str: SharedString::from(fmt_tokens(r.cache_w)),
            calls_str: SharedString::from(r.reqs.to_string()),
        })
        .collect();
    (view, overflow, has_cr, has_cw)
}

pub fn populate_token_dash(
    dash: &TokenDashWindow,
    selected_days_back: i32,
    last_scan_epoch: i64,
    busy: bool,
    extra: &ExtraCfg,
) {
    let pal = load_palette();
    let eff_font = if !extra.dash_font_family.is_empty() {
        resolve_font_family(&extra.dash_font_family)
    } else {
        pal.font_family.clone()
    };
    let (diamond_cmd, _) = core_ffi::svg_icon_commands(SVG_DIAMOND);

    dash.set_bg(rgb_color(pal.bg, 255));
    dash.set_card_bg(rgb_color(pal.card_bg, 255));
    dash.set_zebra_bg(rgb_color(pal.zebra_bg, 255));
    dash.set_bar_start(rgb_color(pal.bar_start, 255));
    dash.set_bar_end(rgb_color(pal.bar_end, 255));
    dash.set_border(rgb_color(pal.border, 255));
    dash.set_fg(rgb_color(pal.fg, 255));
    dash.set_fg_dim(rgb_color(pal.fg_dim, 255));
    dash.set_pink(rgb_color(pal.pink, 255));
    dash.set_pink_deep(rgb_color(pal.pink_deep, 255));
    dash.set_icon_color(rgb_color(pal.icon, 255));
    dash.set_icon_commands(SharedString::from(diamond_cmd));
    dash.set_font_family(SharedString::from(eff_font));
    dash.set_busy(busy);

    let ramp_colors: Vec<Color> = pal.ramp.iter().map(|&c| rgb_color(c, 255)).collect();
    dash.set_heat_ramp(ModelRc::new(VecModel::from(ramp_colors)));

    let enabled = core_ffi::cfg_tokens_enabled();
    let today = core_ffi::tok_today();
    let all = core_ffi::tok_all();
    let has_data = enabled && !(today < 0 && all == 0);
    dash.set_has_data(has_data);

    if !has_data {
        let msg = if enabled {
            "No token data. Check tokens.sources or tokens.cachePath."
        } else {
            "Token usage is off. Set tokens.enabled to true in config.json."
        };
        dash.set_empty_message(SharedString::from(msg));
        return;
    }

    let cards = vec![
        StatCardData {
            label: "Today".into(),
            value: SharedString::from(fmt_tokens(today.max(0))),
        },
        StatCardData {
            label: "Last 7 days".into(),
            value: SharedString::from(fmt_tokens(core_ffi::tok_week().max(0))),
        },
        StatCardData {
            label: "Last 30 days".into(),
            value: SharedString::from(fmt_tokens(core_ffi::tok_month().max(0))),
        },
        StatCardData {
            label: "All time".into(),
            value: SharedString::from(fmt_tokens(all.max(0))),
        },
    ];
    dash.set_stat_cards(ModelRc::new(VecModel::from(cards)));

    // Heatmap quantile thresholds over nonzero days (same as dash.c / dash.js).
    let days = core_ffi::tok_day_count();
    let mut nonzero: Vec<i64> = (0..days)
        .map(core_ffi::tok_day_total)
        .filter(|&v| v > 0)
        .collect();
    nonzero.sort_unstable();
    let (t1, t2, t3) = if !nonzero.is_empty() {
        let n = nonzero.len();
        (nonzero[n / 4], nonzero[n / 2], nonzero[(n * 3) / 4])
    } else {
        (1, 1, 1)
    };

    let now = core_ffi::now_sec();
    let (_, _, end_dow, _) = local_date_for_days_back(now, 0);

    let mut months = Vec::new();
    let mut last_month: Option<usize> = None;
    for wk in 0..HM_WEEKS {
        let db0 = (HM_WEEKS - 1 - wk) * 7 + end_dow;
        if db0 >= 0 && db0 < days {
            let (_, m_idx, _, mday) = local_date_for_days_back(now, db0);
            // Match Windows p_ui.c:2127: skip partial trailing month at column 0 so labels never collide.
            if last_month != Some(m_idx) && mday <= 21 {
                months.push(MonthLabelData {
                    col: wk,
                    text: SharedString::from(MONTH_NAMES[m_idx]),
                });
                last_month = Some(m_idx);
            }
        }
    }
    dash.set_month_labels(ModelRc::new(VecModel::from(months)));

    let mut cells = Vec::with_capacity((HM_WEEKS * 7) as usize);
    for wk in 0..HM_WEEKS {
        for dow in 0..7 {
            let days_back = (HM_WEEKS - 1 - wk) * 7 + end_dow - dow;
            if days_back < 0 || days_back >= days {
                cells.push(HeatCellData {
                    col: wk,
                    row: dow,
                    days_back: -1,
                    level: 0,
                    valid: false,
                    date_label: SharedString::new(),
                    total_label: SharedString::new(),
                });
                continue;
            }
            let val = core_ffi::tok_day_total(days - 1 - days_back);
            let level = if val <= 0 {
                0
            } else if val <= t1 {
                1
            } else if val <= t2 {
                2
            } else if val <= t3 {
                3
            } else {
                4
            };
            let (date_label, _, _, _) = local_date_for_days_back(now, days_back);
            cells.push(HeatCellData {
                col: wk,
                row: dow,
                days_back,
                level,
                valid: true,
                date_label: SharedString::from(date_label),
                total_label: SharedString::from(fmt_tokens(val.max(0))),
            });
        }
    }
    dash.set_heat_cells(ModelRc::new(VecModel::from(cells)));
    dash.set_selected_days_back(selected_days_back);

    let scoped = selected_days_back >= 0 && selected_days_back < days;
    if scoped {
        let (dstr, _, _, _) = local_date_for_days_back(now, selected_days_back);
        let dtot = core_ffi::tok_day_total(days - 1 - selected_days_back).max(0);
        dash.set_scope_badge(SharedString::from(dstr.clone()));
        dash.set_selected_day_summary(SharedString::from(format!(
            "Scoped to {dstr} · {} tokens",
            fmt_tokens(dtot)
        )));
    } else {
        dash.set_scope_badge(SharedString::new());
        dash.set_selected_day_summary(SharedString::new());
    }

    // BY APP (scoped to selected day if picked — Linux v1.6.10 richer behavior)
    let app_n = core_ffi::tok_app_count();
    let mut apps = Vec::new();
    for i in 0..app_n {
        let raw_name = core_ffi::tok_app_name(i);
        let label = core_ffi::tok_app_label(i);
        let (sum, in_t, out_t, cr, cw, reqs) = if scoped {
            core_ffi::tok_day_app(selected_days_back, i)
        } else {
            (
                core_ffi::tok_app_sum(i),
                core_ffi::tok_app_in(i),
                core_ffi::tok_app_out(i),
                core_ffi::tok_app_cr(i),
                core_ffi::tok_app_cw(i),
                core_ffi::tok_app_reqs(i),
            )
        };
        if reqs <= 0 && sum <= 0 {
            continue;
        }
        apps.push(AggRow {
            dot: app_dot_color(&raw_name, pal.pink_deep, pal.yellow),
            label,
            sum,
            in_tok: in_t,
            out_tok: out_t,
            cache_r: cr,
            cache_w: cw,
            reqs,
        });
    }
    let (app_rows, _, app_cr, app_cw) = to_table_rows(apps, Some(10));
    dash.set_app_cache_r(app_cr);
    dash.set_app_cache_w(app_cw);
    dash.set_app_rows(ModelRc::new(VecModel::from(app_rows)));

    // BY MODEL (scoped to selected day + distinct keyColor dot, theme-pink gradient bar)
    let mdl_n = core_ffi::tok_model_count();
    let mut models = Vec::new();
    for i in 0..mdl_n {
        let label = core_ffi::tok_model_label(i);
        let (sum, in_t, out_t, cr, cw, reqs) = if scoped {
            core_ffi::tok_day_model(selected_days_back, i)
        } else {
            (
                core_ffi::tok_model_sum(i),
                core_ffi::tok_model_in(i),
                core_ffi::tok_model_out(i),
                core_ffi::tok_model_cr(i),
                core_ffi::tok_model_cw(i),
                core_ffi::tok_model_reqs(i),
            )
        };
        if reqs <= 0 && sum <= 0 {
            continue;
        }
        models.push(AggRow {
            dot: key_color(&label),
            label,
            sum,
            in_tok: in_t,
            out_tok: out_t,
            cache_r: cr,
            cache_w: cw,
            reqs,
        });
    }
    let mdl_cap = extra
        .dash_model_rows
        .unwrap_or_else(|| core_ffi::tok_model_row_cap() as usize);
    let (model_rows, overflow, mdl_cr, mdl_cw) = to_table_rows(models, Some(mdl_cap));
    dash.set_model_cache_r(mdl_cr);
    dash.set_model_cache_w(mdl_cw);
    dash.set_model_rows(ModelRc::new(VecModel::from(model_rows)));
    dash.set_more_models_text(if overflow > 0 {
        SharedString::from(format!("+{overflow} more models"))
    } else {
        SharedString::new()
    });
    dash.set_last_scan_text(if last_scan_epoch > 0 {
        SharedString::from(format!("last scan {}", fmt_hms(last_scan_epoch)))
    } else {
        SharedString::new()
    });
}

pub fn populate_subs_board(subs: &SubsBoardWindow, busy: bool, extra: &ExtraCfg) {
    let pal = load_palette();
    let eff_font = if !extra.dash_font_family.is_empty() {
        resolve_font_family(&extra.dash_font_family)
    } else {
        pal.font_family.clone()
    };
    let (gauge_cmd, _) = core_ffi::svg_icon_commands(SVG_GAUGE);

    subs.set_bg(rgb_color(pal.bg, 255));
    subs.set_card_bg(rgb_color(pal.card_bg, 255));
    subs.set_head_bg(rgb_color(pal.head_bg, 255));
    // Exact Windows track blend from p_ui.c:2562: blendCr(t.card, t.dim, 31)
    subs.set_track_color(rgb_color(blend_rgb(pal.card_bg, pal.fg_dim, 31), 255));
    subs.set_border(rgb_color(pal.border, 255));
    subs.set_fg(rgb_color(pal.fg, 255));
    subs.set_fg_dim(rgb_color(pal.fg_dim, 255));
    subs.set_pink(rgb_color(pal.pink, 255));
    subs.set_pink_deep(rgb_color(pal.pink_deep, 255));
    subs.set_icon_color(rgb_color(pal.icon, 255));
    subs.set_icon_commands(SharedString::from(gauge_cmd));
    // Measured font ink-center shifts: (box_center - ink_center) / em
    let lower_ff = eff_font.to_ascii_lowercase();
    let (digit_shift, left_shift) = if lower_ff.contains("segoe print") {
        (-0.045_f32, 0.030_f32)
    } else if lower_ff.contains("comic relief") {
        (0.015_f32, 0.025_f32)
    } else {
        (0.010_f32, 0.015_f32)
    };
    subs.set_font_family(SharedString::from(eff_font));
    subs.set_digit_y_shift(digit_shift);
    subs.set_left_y_shift(left_shift);
    subs.set_busy(busy);

    let epoch_ms = core_ffi::subs_fetched_epoch_ms();
    let fetched_str = if epoch_ms > 0 {
        fmt_hms_local_ms(epoch_ms)
    } else {
        "\u{2014}".to_string()
    };

    let mut panels = Vec::new();
    if core_ffi::subs_enabled() {
        let n = core_ffi::subs_provider_count().min(6);
        for i in 0..n {
            if !core_ffi::subs_prov_enabled(i) {
                continue;
            }
            let label = core_ffi::subs_prov_label(i);
            let plan = core_ffi::subs_prov_plan(i);
            let (stale, wins) = core_ffi::subs_prov_wins(i);
            let dot = pal.ramp[(i as usize) % pal.ramp.len()];

            // Exact Windows pill logic from native/src/p_ui.c:2498-2514
            let mut lowest = 1000;
            let mut any_w = false;
            for w in &wins {
                if w.rem < 0 {
                    continue;
                }
                any_w = true;
                if w.rem < lowest {
                    lowest = w.rem;
                }
            }
            let (has_pill, pill_text, pill_col, pill_bg) = if stale {
                (
                    true,
                    "STALE",
                    pal.yellow,
                    blend_rgb(pal.head_bg, pal.yellow, 31),
                )
            } else if !any_w {
                (false, "", pal.fg_dim, pal.head_bg)
            } else if lowest <= 0 {
                (
                    true,
                    "CAPPED",
                    pal.warn,
                    blend_rgb(pal.head_bg, pal.warn, 20),
                )
            } else if lowest <= 10 {
                (
                    true,
                    "NEAR CAP",
                    pal.warn,
                    blend_rgb(pal.head_bg, pal.warn, 20),
                )
            } else {
                (true, "OK", pal.good, blend_rgb(pal.head_bg, pal.good, 20))
            };

            let win_views: Vec<SubsWinView> = wins
                .into_iter()
                .map(|w| {
                    let unk = w.rem < 0;
                    let rem = if unk { 0 } else { w.rem.clamp(0, 100) };
                    let credit_line = if w.used >= 0 && w.total > 0 {
                        let left = (w.total - w.used).max(0);
                        format!(
                            "{} left of {}",
                            core_ffi::subs_fmt_num(left as i64),
                            core_ffi::subs_fmt_num(w.total as i64)
                        )
                    } else if w.pct < 0 {
                        "reset-only pool".to_string()
                    } else {
                        format!("{}% used", w.pct.clamp(0, 100))
                    };
                    SubsWinView {
                        label: SharedString::from(w.label.to_ascii_uppercase()),
                        pct_text: SharedString::from(if unk {
                            "\u{2014}".to_string()
                        } else {
                            rem.to_string()
                        }),
                        pct_sign: SharedString::from(if unk { "" } else { "%" }),
                        sub_text: SharedString::from("left"),
                        credit_line: SharedString::from(credit_line),
                        reset_line: SharedString::from(fmt_reset_countdown(w.reset_at)),
                        arc_commands: SharedString::from(if unk {
                            String::new()
                        } else {
                            donut_arc_commands(rem)
                        }),
                        arc_color: rgb_color(pal.pink_deep, 255),
                    }
                })
                .collect();

            let empty_text = if stale {
                "stale \u{2014} no data yet"
            } else {
                "no windows reported"
            };
            panels.push(SubsPanelView {
                label: SharedString::from(label),
                plan: SharedString::from(plan),
                dot_color: rgb_color(dot, 255),
                has_pill,
                pill_text: SharedString::from(pill_text),
                pill_color: rgb_color(pill_col, 255),
                pill_bg: rgb_color(pill_bg, 255),
                pill_border: rgb_color(pill_col, 255),
                fetched_time: SharedString::from(fetched_str.clone()),
                empty_text: SharedString::from(empty_text),
                windows: ModelRc::new(VecModel::from(win_views)),
            });
        }
    }

    subs.set_panels(ModelRc::new(VecModel::from(panels)));
}
