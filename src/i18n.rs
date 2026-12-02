//! UI strings: English, Turkish, German, French, Spanish, Russian.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    English,
    Turkish,
    German,
    French,
    Spanish,
    Russian,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::English, Lang::Turkish, Lang::German, Lang::French, Lang::Spanish, Lang::Russian];

    pub fn native_name(self) -> &'static str {
        match self {
            Lang::English => "English",
            Lang::Turkish => "Türkçe",
            Lang::German => "Deutsch",
            Lang::French => "Français",
            Lang::Spanish => "Español",
            Lang::Russian => "Русский",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    pub fn system_default() -> Lang {
        use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
        match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
            0x1F => Lang::Turkish,
            0x07 => Lang::German,
            0x0C => Lang::French,
            0x0A => Lang::Spanish,
            0x19 => Lang::Russian,
            _ => Lang::English,
        }
    }
}

type Row = (&'static str, [&'static str; 6]);

// key, [en, tr, de, fr, es, ru]
const TABLE: &[Row] = &[
    ("Memory", ["Memory", "Bellek", "Speicher", "Mémoire", "Memoria", "Память"]),
    ("Settings", ["Settings", "Ayarlar", "Einstellungen", "Paramètres", "Ajustes", "Настройки"]),
    ("Exclusions", ["Exclusions", "Hariç tutulanlar", "Ausnahmen", "Exclusions", "Exclusiones", "Исключения"]),
    ("History", ["History", "Geçmiş", "Verlauf", "Historique", "Historial", "История"]),
    ("PhysicalMemory", ["Physical memory", "Fiziksel bellek", "Physischer Speicher", "Mémoire physique", "Memoria física", "Физическая память"]),
    ("VirtualMemory", ["Virtual memory (commit)", "Sanal bellek (commit)", "Virtueller Speicher (Commit)", "Mémoire virtuelle (commit)", "Memoria virtual (commit)", "Виртуальная память (commit)"]),
    ("Used", ["used", "kullanılan", "belegt", "utilisée", "en uso", "занято"]),
    ("Free", ["free", "boş", "frei", "libre", "libre", "свободно"]),
    ("MemoryAreas", ["Memory areas", "Bellek alanları", "Speicherbereiche", "Zones mémoire", "Áreas de memoria", "Области памяти"]),
    ("Optimize", ["Optimize", "Optimize et", "Optimieren", "Optimiser", "Optimizar", "Оптимизировать"]),
    ("Optimizing", ["Optimizing", "Optimize ediliyor", "Optimiere", "Optimisation", "Optimizando", "Оптимизация"]),
    ("MemoryOptimized", ["Memory optimized", "Bellek optimize edildi", "Speicher optimiert", "Mémoire optimisée", "Memoria optimizada", "Память оптимизирована"]),
    ("Freed", ["freed", "boşaltıldı", "freigegeben", "libérés", "liberados", "освобождено"]),
    ("Errors", ["errors", "hata", "Fehler", "erreurs", "errores", "ошибок"]),
    ("LastOptimization", ["Last optimization", "Son optimizasyon", "Letzte Optimierung", "Dernière optimisation", "Última optimización", "Последняя оптимизация"]),
    ("WorkingSet", ["Working set (processes)", "Çalışma kümesi (işlemler)", "Arbeitssatz (Prozesse)", "Plage de travail (processus)", "Conjunto de trabajo (procesos)", "Рабочий набор (процессы)"]),
    ("SystemFileCache", ["System file cache", "Sistem dosyası önbelleği", "System-Dateicache", "Cache de fichiers système", "Caché de archivos del sistema", "Системный файловый кэш"]),
    ("ModifiedFileCache", ["Modified file cache (flush disks)", "Değiştirilmiş dosya önbelleği (disk flush)", "Geänderter Dateicache (Laufwerke leeren)", "Cache de fichiers modifiés (vider les disques)", "Caché de archivos modificados (vaciar discos)", "Изменённый файловый кэш (сброс дисков)"]),
    ("ModifiedPageList", ["Modified page list", "Değiştirilmiş sayfa listesi", "Liste geänderter Seiten", "Liste des pages modifiées", "Lista de páginas modificadas", "Список изменённых страниц"]),
    ("StandbyListLowPriority", ["Standby list (low priority)", "Bekleme listesi (düşük öncelik)", "Standby-Liste (niedrige Priorität)", "Liste d'attente (basse priorité)", "Lista en espera (baja prioridad)", "Резервный список (низкий приоритет)"]),
    ("StandbyList", ["Standby list (full)", "Bekleme listesi (tamamı)", "Standby-Liste (vollständig)", "Liste d'attente (complète)", "Lista en espera (completa)", "Резервный список (весь)"]),
    ("CombinedPageList", ["Combined page list", "Birleştirilmiş sayfa listesi", "Kombinierte Seitenliste", "Liste des pages combinées", "Lista de páginas combinadas", "Список объединённых страниц"]),
    ("RegistryCache", ["Registry cache", "Kayıt defteri önbelleği", "Registrierungscache", "Cache du registre", "Caché del registro", "Кэш реестра"]),
    ("StandbyHint", [
        "Purging the full standby list also drops useful file cache; use sparingly.",
        "Bekleme listesinin tamamını temizlemek faydalı dosya önbelleğini de siler; dikkatli kullanın.",
        "Das Leeren der gesamten Standby-Liste verwirft auch nützlichen Dateicache; sparsam verwenden.",
        "Vider toute la liste d'attente supprime aussi un cache de fichiers utile ; à utiliser avec modération.",
        "Vaciar toda la lista en espera también elimina caché útil; úselo con moderación.",
        "Полная очистка резервного списка удаляет и полезный файловый кэш; используйте умеренно.",
    ]),
    ("AutoOptimization", ["Auto optimization", "Otomatik optimizasyon", "Automatische Optimierung", "Optimisation automatique", "Optimización automática", "Автооптимизация"]),
    ("Every", ["Every", "Her", "Alle", "Toutes les", "Cada", "Каждые"]),
    ("Hours", ["hours", "saatte bir", "Stunden", "heures", "horas", "ч."]),
    ("Off", ["off", "kapalı", "aus", "désactivé", "desactivado", "выкл."]),
    ("WhenFreeBelow", ["When free memory is below", "Boş bellek şunun altına düşünce", "Wenn freier Speicher unter", "Quand la mémoire libre est sous", "Cuando la memoria libre baje de", "Когда свободной памяти меньше"]),
    ("Cooldown", ["Minimum minutes between low-memory runs", "Düşük bellek optimizasyonları arası min. dakika", "Mindestabstand (Minuten) zwischen Läufen", "Minutes minimum entre deux exécutions", "Minutos mínimos entre ejecuciones", "Минимум минут между запусками"]),
    ("AutoHandledByService", [
        "Auto optimization is currently handled by the Windows service.",
        "Otomatik optimizasyonu şu an Windows servisi yapıyor.",
        "Die automatische Optimierung übernimmt derzeit der Windows-Dienst.",
        "L'optimisation automatique est actuellement assurée par le service Windows.",
        "La optimización automática la realiza ahora el servicio de Windows.",
        "Автооптимизацию сейчас выполняет служба Windows.",
    ]),
    ("OptimizationHotkey", ["Optimization hotkey", "Optimizasyon kısayol tuşu", "Tastenkürzel zum Optimieren", "Raccourci d'optimisation", "Atajo de optimización", "Горячая клавиша"]),
    ("Enabled", ["Enabled", "Etkin", "Aktiviert", "Activé", "Activado", "Включено"]),
    ("HotkeyNeedsModifier", ["Choose at least one modifier key.", "En az bir değiştirici tuş seçin.", "Mindestens eine Zusatztaste wählen.", "Choisissez au moins une touche de modification.", "Elija al menos una tecla modificadora.", "Выберите хотя бы одну клавишу-модификатор."]),
    ("HotkeyInUse", ["Hotkey is already in use by another program", "Kısayol başka bir program tarafından kullanılıyor", "Tastenkürzel wird bereits von einem anderen Programm verwendet", "Raccourci déjà utilisé par un autre programme", "El atajo ya lo usa otro programa", "Сочетание уже занято другой программой"]),
    ("TrayIcon", ["Tray icon", "Tepsi simgesi", "Taskleistensymbol", "Icône de notification", "Icono de bandeja", "Значок в трее"]),
    ("ShowMemoryUsage", ["Show memory usage in tray icon", "Tepsi simgesinde bellek kullanımını göster", "Speichernutzung im Symbol anzeigen", "Afficher l'utilisation dans l'icône", "Mostrar uso de memoria en el icono", "Показывать загрузку памяти на значке"]),
    ("WarningLevel", ["Warning level", "Uyarı seviyesi", "Warnstufe", "Niveau d'alerte", "Nivel de aviso", "Уровень предупреждения"]),
    ("DangerLevel", ["Danger level", "Tehlike seviyesi", "Gefahrenstufe", "Niveau critique", "Nivel crítico", "Критический уровень"]),
    ("Colors", ["Colors", "Renkler", "Farben", "Couleurs", "Colores", "Цвета"]),
    ("Normal", ["Normal", "Normal", "Normal", "Normal", "Normal", "Норма"]),
    ("Warning", ["Warning", "Uyarı", "Warnung", "Alerte", "Aviso", "Внимание"]),
    ("Danger", ["Danger", "Tehlike", "Gefahr", "Critique", "Crítico", "Опасно"]),
    ("Text", ["Text", "Yazı", "Text", "Texte", "Texto", "Текст"]),
    ("OptimizeOnMiddleClick", ["Optimize on middle mouse click", "Orta tıkla optimize et", "Mit mittlerer Maustaste optimieren", "Optimiser au clic central", "Optimizar con clic central", "Оптимизировать средним щелчком"]),
    ("General", ["General", "Genel", "Allgemein", "Général", "General", "Общие"]),
    ("RunOnStartup", ["Run on startup (elevated, via Task Scheduler)", "Başlangıçta çalıştır (yönetici, Görev Zamanlayıcı ile)", "Beim Anmelden starten (erhöht, per Aufgabenplanung)", "Lancer au démarrage (élevé, via le Planificateur)", "Iniciar con Windows (elevado, con el Programador)", "Запуск при входе (с правами администратора, через Планировщик)"]),
    ("StartMenuShortcut", ["Start menu shortcut", "Başlat menüsü kısayolu", "Startmenü-Verknüpfung", "Raccourci du menu Démarrer", "Acceso directo en el menú Inicio", "Ярлык в меню «Пуск»"]),
    ("StartMinimized", ["Start minimized", "Küçültülmüş başlat", "Minimiert starten", "Démarrer réduit", "Iniciar minimizado", "Запускать свёрнутым"]),
    ("CloseToTray", ["Close to the notification area", "Bildirim alanına kapat", "In den Infobereich schließen", "Fermer dans la zone de notification", "Cerrar al área de notificación", "Закрывать в область уведомлений"]),
    ("CloseAfterOptimization", ["Close after manual optimization", "Manuel optimizasyondan sonra kapat", "Nach manueller Optimierung beenden", "Quitter après une optimisation manuelle", "Cerrar tras optimizar manualmente", "Закрывать после ручной оптимизации"]),
    ("AlwaysOnTop", ["Always on top", "Her zaman üstte", "Immer im Vordergrund", "Toujours au premier plan", "Siempre visible", "Поверх всех окон"]),
    ("RunOnLowPriority", ["Run on low priority", "Düşük öncelikte çalıştır", "Mit niedriger Priorität ausführen", "Exécuter en basse priorité", "Ejecutar con baja prioridad", "Низкий приоритет"]),
    ("ShowNotifications", ["Show optimization notifications", "Optimizasyon bildirimlerini göster", "Benachrichtigungen anzeigen", "Afficher les notifications", "Mostrar notificaciones", "Показывать уведомления"]),
    ("ShowVirtualMemory", ["Show virtual memory", "Sanal belleği göster", "Virtuellen Speicher anzeigen", "Afficher la mémoire virtuelle", "Mostrar memoria virtual", "Показывать виртуальную память"]),
    ("Theme", ["Theme", "Tema", "Design", "Thème", "Tema", "Тема"]),
    ("Dark", ["Dark", "Koyu", "Dunkel", "Sombre", "Oscuro", "Тёмная"]),
    ("Light", ["Light", "Açık", "Hell", "Clair", "Claro", "Светлая"]),
    ("Language", ["Language", "Dil", "Sprache", "Langue", "Idioma", "Язык"]),
    ("Service", ["Windows service", "Windows servisi", "Windows-Dienst", "Service Windows", "Servicio de Windows", "Служба Windows"]),
    ("ServiceHelp", [
        "Runs scheduled and low-memory optimizations in the background, even before anyone logs in.",
        "Zamanlanmış ve düşük bellek optimizasyonlarını arka planda, kimse oturum açmadan bile çalıştırır.",
        "Führt geplante und Low-Memory-Optimierungen im Hintergrund aus, auch vor der Anmeldung.",
        "Exécute les optimisations planifiées et en cas de mémoire faible en arrière-plan, même avant la connexion.",
        "Ejecuta optimizaciones programadas y por poca memoria en segundo plano, incluso antes de iniciar sesión.",
        "Выполняет плановую и аварийную оптимизацию в фоне, даже до входа в систему.",
    ]),
    ("InstallService", ["Install service", "Servisi kur", "Dienst installieren", "Installer le service", "Instalar servicio", "Установить службу"]),
    ("UninstallService", ["Remove service", "Servisi kaldır", "Dienst entfernen", "Supprimer le service", "Quitar servicio", "Удалить службу"]),
    ("ServiceRunning", ["Service is running", "Servis çalışıyor", "Dienst läuft", "Le service est en cours d'exécution", "El servicio está en ejecución", "Служба работает"]),
    ("ServiceStopped", ["Service is installed but stopped", "Servis kurulu ama durmuş", "Dienst installiert, aber gestoppt", "Service installé mais arrêté", "Servicio instalado pero detenido", "Служба установлена, но остановлена"]),
    ("ServiceNotInstalled", ["Service is not installed", "Servis kurulu değil", "Dienst ist nicht installiert", "Le service n'est pas installé", "El servicio no está instalado", "Служба не установлена"]),
    ("Reset", ["Reset to defaults", "Varsayılanlara sıfırla", "Auf Standard zurücksetzen", "Réinitialiser", "Restablecer valores", "Сбросить настройки"]),
    ("ResetConfirm", ["Really reset all settings?", "Tüm ayarlar sıfırlansın mı?", "Wirklich alle Einstellungen zurücksetzen?", "Vraiment tout réinitialiser ?", "¿Restablecer todos los ajustes?", "Сбросить все настройки?"]),
    ("Yes", ["Yes", "Evet", "Ja", "Oui", "Sí", "Да"]),
    ("No", ["No", "Hayır", "Nein", "Non", "No", "Нет"]),
    ("About", ["About", "Hakkında", "Über", "À propos", "Acerca de", "О программе"]),
    ("Version", ["Version", "Sürüm", "Version", "Version", "Versión", "Версия"]),
    ("AboutText", [
        "Free and open source. Inspired by Windows Memory Cleaner by Igor Mundstein.",
        "Ücretsiz ve açık kaynak. Igor Mundstein'in Windows Memory Cleaner uygulamasından esinlenilmiştir.",
        "Kostenlos und quelloffen. Inspiriert von Windows Memory Cleaner von Igor Mundstein.",
        "Gratuit et open source. Inspiré de Windows Memory Cleaner d'Igor Mundstein.",
        "Gratuito y de código abierto. Inspirado en Windows Memory Cleaner de Igor Mundstein.",
        "Бесплатно и с открытым кодом. Вдохновлено Windows Memory Cleaner от Igor Mundstein.",
    ]),
    ("OpenDataFolder", ["Open data folder", "Veri klasörünü aç", "Datenordner öffnen", "Ouvrir le dossier des données", "Abrir carpeta de datos", "Открыть папку данных"]),
    ("ExclusionsHelp", ["These processes are skipped when trimming working sets.", "Bu işlemlerin çalışma kümesi temizlenmez.", "Diese Prozesse werden beim Trimmen übersprungen.", "Ces processus sont ignorés lors de la réduction.", "Estos procesos se omiten al recortar.", "Эти процессы не затрагиваются при очистке."]),
    ("ProcessName", ["process name (e.g. game.exe)", "işlem adı (örn. oyun.exe)", "Prozessname (z. B. spiel.exe)", "nom du processus (ex. jeu.exe)", "nombre del proceso (p. ej. juego.exe)", "имя процесса (напр. game.exe)"]),
    ("Add", ["Add", "Ekle", "Hinzufügen", "Ajouter", "Añadir", "Добавить"]),
    ("Remove", ["Remove", "Kaldır", "Entfernen", "Retirer", "Quitar", "Удалить"]),
    ("RunningProcesses", ["Pick a running process", "Çalışan bir işlem seç", "Laufenden Prozess wählen", "Choisir un processus", "Elegir un proceso en ejecución", "Выбрать запущенный процесс"]),
    ("NoHistory", ["No optimizations yet.", "Henüz optimizasyon yok.", "Noch keine Optimierungen.", "Aucune optimisation pour l'instant.", "Aún no hay optimizaciones.", "Оптимизаций пока не было."]),
    ("OpenLog", ["Open log file", "Günlük dosyasını aç", "Protokoll öffnen", "Ouvrir le journal", "Abrir registro", "Открыть журнал"]),
    ("Show", ["Show", "Göster", "Anzeigen", "Afficher", "Mostrar", "Показать"]),
    ("Hide", ["Hide", "Gizle", "Ausblenden", "Masquer", "Ocultar", "Скрыть"]),
    ("Exit", ["Exit", "Çıkış", "Beenden", "Quitter", "Salir", "Выход"]),
    ("Expand", ["Expand", "Genişlet", "Erweitern", "Agrandir", "Expandir", "Развернуть"]),
    ("Collapse", ["Compact", "Kompakt", "Kompakt", "Compact", "Compacto", "Мини"]),
    ("Manual", ["manual", "manuel", "manuell", "manuelle", "manual", "вручную"]),
    ("Hotkey", ["hotkey", "kısayol", "Tastenkürzel", "raccourci", "atajo", "горячая клавиша"]),
    ("Tray", ["tray", "tepsi", "Infobereich", "notification", "bandeja", "трей"]),
    ("Schedule", ["schedule", "zamanlama", "Zeitplan", "planification", "programada", "по расписанию"]),
    ("LowMemory", ["low memory", "düşük bellek", "wenig Speicher", "mémoire faible", "poca memoria", "мало памяти"]),
    ("CommandLine", ["command line", "komut satırı", "Befehlszeile", "ligne de commande", "línea de comandos", "командная строка"]),
    ("NotAdmin", [
        "Not running as administrator — most memory areas will fail.",
        "Yönetici olarak çalışmıyor — çoğu bellek alanı başarısız olacak.",
        "Nicht als Administrator gestartet — die meisten Bereiche schlagen fehl.",
        "Pas exécuté en administrateur — la plupart des zones échoueront.",
        "No se ejecuta como administrador: la mayoría de áreas fallarán.",
        "Запущено без прав администратора — большинство областей не очистится.",
    ]),
    ("NothingSelected", ["Select at least one memory area.", "En az bir bellek alanı seçin.", "Mindestens einen Bereich auswählen.", "Sélectionnez au moins une zone.", "Seleccione al menos un área.", "Выберите хотя бы одну область."]),
];

pub fn t(lang: Lang, key: &str) -> &'static str {
    for (k, v) in TABLE {
        if *k == key {
            return v[lang.index()];
        }
    }
    debug_assert!(false, "missing translation key {key}");
    "?"
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_unique_and_filled() {
        let mut seen = std::collections::HashSet::new();
        for (k, v) in super::TABLE {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert!(v.iter().all(|s| !s.is_empty()), "empty translation for {k}");
        }
        for a in crate::memory::Area::ORDER {
            for l in super::Lang::ALL {
                assert_ne!(super::t(l, a.key()), "?");
            }
        }
    }
}
