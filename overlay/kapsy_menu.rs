                ui.separator();
                {
                    let beside = |name: &str| {
                        std::env::current_exe()
                            .ok()
                            .map(|p| p.with_file_name(name))
                            .filter(|p| p.is_file())
                    };
                    let page = beside("Zakreslovani.html");
                    if ui
                        .add_enabled(page.is_some(), egui::Button::new("Kapsy: zakreslit na model…"))
                        .clicked()
                        && let Some(page) = page
                    {
                        let _ = std::process::Command::new("explorer").arg(page).spawn();
                        ui.close();
                    }
                    let tool = beside("kapsy.exe");
                    if ui
                        .add_enabled(tool.is_some(), egui::Button::new("Kapsy: vytvořit G-kód"))
                        .on_hover_text("Zpracuje nejnovější soubor značek ve Stažených souborech")
                        .clicked()
                        && let Some(tool) = tool
                    {
                        let _ = std::process::Command::new("cmd")
                            .args(["/c", "start", "Kapsy G-kod", "cmd", "/k"])
                            .arg(tool)
                            .spawn();
                        ui.close();
                    }
                }
