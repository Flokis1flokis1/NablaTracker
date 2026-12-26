//! Recording tab: options and recent videos.

use crate::app::App;
use crate::capture::bitrate;
use crate::i18n::{self, t};
use crate::pages::{clickable, combo, reveal};
use crate::record::{Clip, Kind, Sound};
use crate::tf;
use crate::theme::*;
use eframe::egui::{self, Align2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// One option per row: name on the left, control on the right.
fn row(ui: &mut Ui, label: &str, hint: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        let (r, resp) = ui.allocate_exact_size(vec2(250.0, 28.0), Sense::hover());
        text_fit(ui.painter(), pos2(r.left(), r.center().y), Align2::LEFT_CENTER, label, body(14.0), TEXT, 245.0);
        if !hint.is_empty() {
            resp.on_hover_text(hint);
        }
        add(ui);
    });
}

/// Area on top of something already drawn, without pushing what comes next.
fn over(ui: &mut Ui, r: Rect) -> Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(r))
}

fn dim(ui: &mut Ui, s: impl Into<String>) {
    ui.add(egui::Label::new(egui::RichText::new(s).color(DIM)).wrap());
}

fn size(bytes: u64) -> String {
    let mb = bytes as f64 / (1 << 20) as f64;
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else if mb < 9.95 {
        format!("{mb:.1} MB")
    } else { format!("{mb:.0} MB") }
}

fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn open(path: &PathBuf) {
    let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
}

impl App {
    fn clip_row(&mut self, ui: &mut Ui, c: &Clip) {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
        let resp = clickable(resp, t("Assistir", "Play", "再生"));
        card(ui.painter(), r);
        if resp.hovered() {
            cut_rect(ui.painter(), r, 10.0, PANEL_HI, Stroke::new(1.0, LIME));
        }
        let game = self.game.clone();
        let song = c.mid.and_then(|m| game.as_ref()?.song(m));
        let art = Rect::from_min_size(r.min + vec2(7.0, 7.0), vec2(44.0, 44.0));
        let tex = self.jacket(song.and_then(|s| s.jacket("_s")), 108);
        let p = ui.painter().clone();
        frame_image(&p, tex.as_ref(), &self.skin, art);

        let folder = Rect::from_center_size(pos2(r.right() - 66.0, r.center().y), vec2(112.0, 34.0));
        let button = tab(&mut over(ui, folder), t("PASTA", "FOLDER", "フォルダー"), false, 112.0);
        let mut right = folder.left() - 16.0;
        if let Some((ty, score_)) = c.result {
            score(&p, pos2(right, r.center().y + 9.0), 18.0, score_);
            right -= 140.0;
            if let Some(ch) = song.and_then(|s| s.chart(ty)) {
                let b = Rect::from_center_size(pos2(right - 34.0, r.center().y), vec2(68.0, 22.0));
                self.skin.badge(&p, b, ch.key, ch.level);
                right -= 80.0;
            }
        }
        let x = art.right() + 12.0;
        let title = match (song, c.kind) {
            (Some(s), _) => s.title.clone(),
            (None, Kind::Manual) => t("Gravação manual", "Manual recording", "手動録画").into(),
            _ => c.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        };
        text_fit(&p, pos2(x, r.top() + 19.0), Align2::LEFT_CENTER, &title, bold(15.0), TEXT, right - x);
        let kind = match c.kind {
            Kind::Restarted => t(" · reiniciada", " · restarted", " · リスタート"),
            Kind::Quit => t(" · incompleta", " · incomplete", " · 途中終了"),
            _ => "",
        };
        let info = format!("{} · {} · {}{kind}", i18n::datetime(c.at), clock(c.secs.round() as u64), size(c.bytes));
        text_fit(&p, pos2(x, r.top() + 40.0), Align2::LEFT_CENTER, &info, body(12.5), DIM, right - x);
        if button.clicked() {
            reveal(&c.path);
        } else if resp.clicked() {
            open(&c.path);
        }
    }

    pub fn record(&mut self, ui: &mut Ui) {
        ui.painter().rect_filled(ui.max_rect().expand(8.0), 0.0, BG.gamma_multiply(0.82));
        let mut o = self.shared.store().cfg.record.clone();
        let old = o.clone();
        let (now, saving, error, warning, mut clips) = {
            let s = self.shared.recorder();
            (s.now, s.saving, s.error.clone(), s.warning.clone(), s.clips.clone())
        };
        let playing = self.shared.playing.load(Ordering::Relaxed);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Status
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 74.0), Sense::hover());
            let p = ui.painter().clone();
            card(&p, r);
            let (title, line, color) = if let Some((since, mid)) = now {
                ui.ctx().request_repaint_after(Duration::from_millis(500));
                let song = mid.and_then(|m| self.game.as_ref()?.song(m)).map_or(String::new(), |s| s.title.clone());
                (tf!("GRAVANDO {}", "RECORDING {}", "録画中 {}", clock(since.elapsed().as_secs())), song, RED)
            } else if saving {
                (t("SALVANDO O VÍDEO", "SAVING THE VIDEO", "動画を保存中").into(), String::new(), GOLD)
            } else if o.folder.is_none() {
                (t("ESCOLHA UMA PASTA", "CHOOSE A FOLDER", "フォルダーを選択してください").into(), t("Nada é gravado enquanto não houver uma pasta para os vídeos.", "Nothing is recorded until there is a folder for the videos.", "動画の保存先を選ぶまで録画されません。").into(), GOLD)
            } else if !o.auto {
                (t("GRAVAÇÃO AUTOMÁTICA DESLIGADA", "AUTOMATIC RECORDING IS OFF", "自動録画オフ").into(), String::new(), DIM)
            } else if playing {
                (t("PRONTO", "READY", "準備完了").into(), t("Começa sozinho quando a música iniciar.", "Starts by itself when the song begins.", "楽曲が始まると自動的に録画します。").into(), LIME)
            } else {
                (t("ESPERANDO O JOGO", "WAITING FOR THE GAME", "ゲーム待機中").into(), t("Deixe o Nabla Tracker aberto enquanto joga; pode ficar minimizado.", "Keep Nabla Tracker open while you play; minimized is fine.", "プレー中はNabla Trackerを起動しておいてください(最小化可)。").into(), LIME)
            };
            p.circle_filled(pos2(r.left() + 24.0, r.center().y), 7.0, color);
            let w = r.width() - 270.0;
            let y = if line.is_empty() { r.center().y } else { r.center().y - 12.0 };
            text_fit(&p, pos2(r.left() + 46.0, y), Align2::LEFT_CENTER, &title, display(15.0), TEXT, w);
            text_fit(&p, pos2(r.left() + 46.0, r.center().y + 14.0), Align2::LEFT_CENTER, &line, body(13.0), DIM, w);
            if playing && o.folder.is_some() {
                let b = Rect::from_center_size(pos2(r.right() - 106.0, r.center().y), vec2(184.0, 34.0));
                let label = if now.is_some() { t("PARAR", "STOP", "停止") } else { t("GRAVAR AGORA", "RECORD NOW", "今すぐ録画") };
                if tab(&mut over(ui, b), label, now.is_some(), 184.0).clicked() {
                    self.shared.manual.store(true, Ordering::Relaxed);
                }
            }
            for m in [&error, &warning].into_iter().flatten() {
                ui.add(egui::Label::new(egui::RichText::new(m).color(WARN)).wrap());
            }

            ui.add_space(10.0);
            heading(ui, t("PASTA DOS VÍDEOS", "VIDEO FOLDER", "動画の保存先"), "");
            if let Some(f) = &o.folder {
                ui.add(egui::Label::new(f.display().to_string()).wrap());
            }
            ui.horizontal(|ui| {
                if tab(ui, t("ESCOLHER PASTA", "CHOOSE FOLDER", "フォルダーを選択"), o.folder.is_none(), 200.0).clicked() {
                    let mut d = rfd::FileDialog::new();
                    if let Some(f) = o.folder.clone().or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("Videos"))) {
                        d = d.set_directory(f);
                    }
                    if let Some(f) = d.pick_folder() {
                        o.folder = Some(f);
                    }
                }
                if let Some(f) = o.folder.clone().filter(|f| f.is_dir())
                    && tab(ui, t("ABRIR PASTA", "OPEN FOLDER", "フォルダーを開く"), false, 200.0).clicked()
                {
                    open(&f);
                }
            });

            ui.add_space(12.0);
            heading(ui, t("QUANDO GRAVAR", "WHEN TO RECORD", "録画のタイミング"), "");
            ui.checkbox(&mut o.auto, t("Gravar cada música automaticamente", "Record every song automatically", "楽曲ごとに自動で録画する"));
            row(ui, t("Começar", "Start", "録画の開始"), "", |ui| {
                combo(ui, "start", 220.0, &mut o.intro, &[(false, t("Quando a pista aparece", "When the track appears", "レーンが表示されたとき")), (true, t("Na tela de apresentação", "On the intro screen", "楽曲紹介画面から"))]);
            });
            row(ui, t("Tempo no resultado", "Time on the result", "リザルト画面の録画時間"), t("Se você sair do resultado antes, a gravação para ali.", "If you leave the result earlier, recording stops there.", "先にリザルト画面を出た場合は、そこで録画を終了します。"), |ui| {
                ui.add(egui::Slider::new(&mut o.result_secs, 0..=60).suffix(" s"));
            });
            row(ui, t("Tentativas reiniciadas", "Restarted attempts", "リスタートした録画"), t("Vale também para músicas abandonadas no meio.", "Also applies to songs you quit halfway.", "途中でやめた楽曲も含みます。"), |ui| {
                combo(ui, "partial", 220.0, &mut o.keep_partial, &[(true, t("Guardar", "Keep", "残す")), (false, t("Apagar", "Delete", "削除する"))]);
            });
            row(ui, t("Descartar vídeos menores que", "Discard videos shorter than", "この長さ未満の動画を破棄"), "", |ui| {
                ui.add(egui::Slider::new(&mut o.min_secs, 0..=60).suffix(" s"));
            });

            ui.add_space(12.0);
            heading(ui, t("IMAGEM", "VIDEO", "映像"), "");
            row(ui, t("O que gravar", "What to record", "録画する範囲"), t("Use a tela inteira se o jogo estiver em tela cheia exclusiva e o vídeo sair preto.", "Use the whole screen if the game is in exclusive fullscreen and the video comes out black.", "排他フルスクリーンで映像が真っ黒になる場合は「画面全体」を選んでください。"), |ui| {
                combo(ui, "source", 220.0, &mut o.screen, &[(false, t("Só a janela do jogo", "Game window only", "ゲームウィンドウのみ")), (true, t("A tela inteira", "The whole screen", "画面全体"))]);
            });
            row(ui, t("Tamanho", "Size", "サイズ"), "", |ui| {
                combo(ui, "size", 220.0, &mut o.scale, &[(100, t("Original", "Original", "オリジナル")), (75, "75%"), (67, "67%"), (50, "50%")]);
            });
            row(ui, t("Quadros por segundo", "Frames per second", "フレームレート"), "", |ui| {
                combo(ui, "fps", 220.0, &mut o.fps, &[(60, "60"), (30, "30")]);
            });
            row(ui, t("Qualidade", "Quality", "画質"), "", |ui| {
                combo(ui, "quality", 220.0, &mut o.quality, &[(0, t("Baixa", "Low", "低")), (1, t("Média", "Medium", "中")), (2, t("Alta", "High", "高")), (3, t("Máxima", "Maximum", "最高"))]);
            });
            row(ui, t("Formato", "Format", "形式"), t("H.265 ocupa cerca de um terço a menos, mas alguns programas não abrem.", "H.265 takes about a third less space, but some programs cannot open it.", "H.265は容量が約3分の1小さくなりますが、再生できないソフトもあります。"), |ui| {
                combo(ui, "codec", 220.0, &mut o.hevc, &[(false, "H.264 (MP4)"), (true, "H.265 (MP4)")]);
            });
            ui.checkbox(&mut o.cursor, t("Mostrar o ponteiro do mouse", "Show the mouse pointer", "マウスポインターを表示する"));
            let side = |v: u32| v * o.scale / 100;
            let rate = bitrate(side(1080), side(1920), o.fps, o.bpp(), o.hevc) as f64 / 8.0 + 24_000.0;
            dim(ui, tf!(
                "Com o jogo em 1080 x 1920, cada minuto ocupa cerca de {}.",
                "With the game at 1080 x 1920, each minute takes about {}.",
                "ゲームが1080×1920の場合、1分あたり約{}です。",
                size((rate * 60.0) as u64)
            ));

            ui.add_space(12.0);
            heading(ui, t("SOM", "SOUND", "音声"), "");
            row(ui, t("O que gravar", "What to record", "録音する音"), "", |ui| {
                combo(ui, "sound", 220.0, &mut o.sound, &[(Sound::Game, t("Só o jogo", "Game only", "ゲームのみ")), (Sound::Speakers, t("Tudo o que o PC toca", "Everything the PC plays", "PCのすべての音")), (Sound::Off, t("Sem som", "No sound", "音声なし"))]);
            });
            ui.checkbox(&mut o.mic, t("Gravar também o microfone", "Record the microphone too", "マイクも録音する"));
            if o.mic {
                row(ui, t("Volume do microfone", "Microphone volume", "マイクの音量"), "", |ui| {
                    ui.add(egui::Slider::new(&mut o.mic_gain, 0..=200).suffix("%"));
                });
            }
            if o.sound != Sound::Off {
                dim(ui, t("Se o jogo usar ASIO ou WASAPI exclusivo, o Windows não deixa gravar o som dele.", "If the game uses ASIO or exclusive WASAPI, Windows does not allow recording its sound.", "ゲームがASIOや排他WASAPIを使っている場合、Windowsの仕様により音声は録音できません。"));
            }

            ui.add_space(12.0);
            heading(ui, t("ESPAÇO", "STORAGE", "容量"), "");
            row(ui, t("Limite para os vídeos", "Limit for the videos", "動画の上限"), t("Ao passar do limite, os vídeos mais antigos gravados pelo Nabla Tracker são apagados. Outros arquivos da pasta nunca são tocados.", "Above the limit, the oldest videos recorded by Nabla Tracker are deleted. Other files in the folder are never touched.", "上限を超えると、Nabla Trackerが録画した古い動画から削除します。フォルダー内のほかのファイルには触れません。"), |ui| {
                combo(ui, "limit", 220.0, &mut o.limit_gb, &[(0, t("Sem limite", "No limit", "無制限")), (10, "10 GB"), (25, "25 GB"), (50, "50 GB"), (100, "100 GB"), (200, "200 GB")]);
            });
            if o.limit_gb > 0 {
                ui.add(egui::Label::new(egui::RichText::new(t("Os vídeos mais antigos serão apagados de vez quando o limite passar.", "The oldest videos will be permanently deleted when the limit is exceeded.", "上限を超えると、古い動画から完全に削除されます。")).color(GOLD)).wrap());
            }

            ui.add_space(12.0);
            clips.sort_by_key(|c| std::cmp::Reverse(c.at));
            clips.truncate(30);
            clips.retain(|c| c.path.is_file());
            heading(ui, t("VÍDEOS RECENTES", "RECENT VIDEOS", "最近の動画"), "");
            if clips.is_empty() {
                dim(ui, t("Nenhum vídeo ainda.", "No videos yet.", "まだ動画はありません。"));
            }
            for c in &clips {
                self.clip_row(ui, c);
            }
            ui.add_space(12.0);
        });
        if o != old {
            let saved = {
                let mut s = self.shared.store();
                s.cfg.record = o;
                s.save_config()
            };
            if let Err(e) = saved {
                self.shared.state().error = Some(e);
            }
        }
    }
}
