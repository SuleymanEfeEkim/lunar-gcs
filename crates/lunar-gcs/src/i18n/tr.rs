//! Turkish (default) translations.

use super::Key;

pub fn text(key: Key) -> &'static str {
    match key {
        // Common
        Key::Close => "Kapat",
        Key::Cancel => "İptal",
        Key::ConfirmCancel => "Vazgeç",
        Key::Save => "Kaydet",
        Key::Delete => "Sil",
        Key::Edit => "Düzenle",
        Key::Confirm => "Onayla",
        Key::NoData => "Veri yok",

        // Top bar & App shell
        Key::SignOut => "Çıkış yap",
        Key::MessagesAndAlerts => "Mesajlar ve Güvenlik Uyarıları",
        Key::AlarmSoundsOnTooltip => "Alarm sesleri açık — tıklayınca susturulur",
        Key::AlarmSoundsMutedTooltip => {
            "Alarm sesleri KAPALI (bu oturum için). Tıklayınca açılır; uygulama yeniden açılınca sesler geri gelir."
        }
        Key::SwitchToLightTheme => "Açık temaya geç",
        Key::SwitchToDarkTheme => "Koyu temaya geç",
        Key::FlyLayoutTitle => "Uçuş Ekranı Düzeni",
        Key::LayoutDefault => "Varsayılan",
        Key::LayoutTestFlight => "Test uçuşu",
        Key::WindowRestore => "Önceki boyut",
        Key::WindowMaximize => "Ekranı kapla",
        Key::WindowMinimize => "Küçült",
        Key::CloseGuardTitle => "Araç arm durumda",
        Key::CloseGuardConsequence => {
            "Yer istasyonu kapanırsa telemetri ve komut bağlantısı kesilir. Yine de kapatılsın mı?"
        }
        Key::Disconnected => "Bağlı değil",
        Key::RebootNowBtn => "Yeniden başlat",
        Key::RebootDisarmFirst => "Önce disarm edin",
        Key::RebootConfirmTitle => "Otopilotu yeniden başlat",
        Key::RebootConfirmDesc => {
            "Otopilot yeniden başlatılacak. Bu sırada araç bağlantısı kısa süre kesilir ve yapılan değişiklikler etkinleşir."
        }

        // Connection badge
        Key::ConnSignedText => "Bağlı · imzalı",
        Key::ConnSignedHint => "MAVLink2 imzalı bağlantı",
        Key::ConnUnsignedText => "Bağlı · korumasız",
        Key::ConnUnsignedHint => {
            "İmzasız bağlantı: başka bir GCS araca komut gönderebilir. Ayarlar sayfası, İmza anahtarları bölümü."
        }
        Key::ConnLostText => "Bağlantı koptu",
        Key::ConnLostHint => "Araçtan heartbeat gelmiyor",
        Key::ConnConnectingText => "Bağlanıyor…",
        Key::ConnConnectingHint => "Bağlantı açılıyor",
        Key::ConnWaitingText => "Araç bekleniyor…",
        Key::ConnWaitingHint => "Bağlantı açık, araçtan heartbeat yok",
        Key::ConnIdleHint => "Araç bağlı değil",

        // KPI strip & popups
        Key::GpsNoFix => "Fix yok",
        Key::KpiFlightMode => "Uçuş Modu",
        Key::KpiModeHint => "Uçuş modu",
        Key::KpiArmedText => "Arm",
        Key::KpiArmedHint => "Uçuş modu · Motorlar arm: pervaneler dönebilir",
        Key::KpiDisarmedText => "Disarm",
        Key::KpiDisarmedHint => "Uçuş modu · Arm durumu: disarm",
        Key::KpiBattery => "Batarya",
        Key::KpiBatteryHint => "Batarya durumu",
        Key::KpiGpsHint => "GPS konumu",
        Key::KpiEkfNormal => "Normal",
        Key::KpiEkfAboveThreshold => "Eşik üstünde",
        Key::KpiEkfHint => "EKF varyansı",
        Key::KpiLinkLost => "Kayıp",
        Key::KpiLinkConnLost => "Bağlantı koptu",
        Key::KpiLinkConnecting => "Bağlanıyor",
        Key::KpiLinkWaiting => "Bekleniyor",
        Key::KpiLinkHint => "Telemetri link kalitesi (100 - paket kaybı %)",
        Key::KpiAltSpeed => "İrtifa · Hız",
        Key::KpiAltSpeedHint => "Bağıl irtifa ve yer hızı",
        Key::PopupNormal => "Normal",
        Key::PopupBattLow => "Düşük — dönüşü planlayın",
        Key::PopupBattCrit => "Kritik — hemen inin veya RTL yapın",
        Key::PopupBattVoltage => "Gerilim",
        Key::PopupBattCurrent => "Akım",
        Key::PopupBattRemaining => "Kalan",
        Key::PopupBattWarnThreshold => "Dikkat eşiği",
        Key::PopupBattWarnThresholdVal => "10.5 V (yedek: %30)",
        Key::PopupBattCritThreshold => "Kritik eşik",
        Key::PopupBattCritThresholdVal => "10.0 V (yedek: %15)",
        Key::PopupGpsGood => "İyi — konum güvenilir",
        Key::PopupGpsWarn => "Zayıf — dikkatli uçun",
        Key::PopupPosUnreliable => "Güvenilmez — konum modlarında uçmayın",
        Key::PopupGpsFixStatus => "Fix durumu",
        Key::PopupGpsSatellites => "Uydu sayısı",
        Key::PopupGpsCriteria => "İyi: 3D fix, en az 8 uydu, HDOP en fazla 1.4",
        Key::PopupEkfGood => "Normal — konum kestirimi sağlıklı",
        Key::PopupEkfWarn => "Dikkat — kestirim zayıflıyor",
        Key::PopupEkfTitle => "EKF (Konum Kestirimi)",
        Key::PopupEkfWorstVariance => "En kötü varyans",
        Key::PopupEkfCriteria => "0.5 üstü dikkat, 0.8 üstü kritik.",
        Key::PopupLinkGood => "İyi",
        Key::PopupLinkWarn => "Zayıf — paket kaybı var, menzile dikkat",
        Key::PopupLinkCrit => "Kritik — bağlantı kopuyor veya koptu",
        Key::PopupLinkTitle => "Telemetri Bağlantısı",
        Key::PopupLinkPacketLoss => "Paket kaybı",
        Key::PopupLinkRxPackets => "Alınan paket",
        Key::PopupLinkTxPackets => "Gönderilen paket",
        Key::PopupLinkLostPackets => "Kayıp paket",
        Key::PopupLinkDataRate => "Veri hızı",
        Key::PopupLinkNoStats => "Bağlantı istatistiği yok",

        // Connection bar
        Key::ConnDisconnect => "Bağlantıyı kes",
        Key::ConnDisconnectTooltip => "Araç bağlantısını sonlandır",
        Key::ConnDisconnectDialogTitle => "Bağlantı kesilsin mi?",
        Key::ConnDisconnectArmedConsequence => {
            "Araç ARMED durumda! Bağlantı kesilirse telemetri ve komut gönderme durur; araçta GCS failsafe (FS_GCS_ENABLE) tetiklenebilir."
        }
        Key::ConnDisconnectDisarmedConsequence => {
            "Telemetri akışı durur ve araca komut gönderilemez."
        }
        Key::ConnAutoConnection => "Otomatik bağlantı",
        Key::ConnProfileFallback => "Profil",
        Key::ConnConnect => "Bağlan",
        Key::ConnSigningDisabled => "MAVLink İmzalama: Devre dışı",
        Key::ConnAuto => "Otomatik",
        Key::ConnUdpListen => "UDP Dinle",
        Key::ConnUdpSend => "UDP Gönder",
        Key::ConnTcpClient => "TCP İstemci",
        Key::ConnUnknownProfile => "Bilinmeyen Profil",
        Key::ConnSerialPorts => "Seri Portlar",
        Key::ConnNoPortsFound => "Port bulunamadı",
        Key::ConnNetworkLinks => "Ağ Bağlantıları",
        Key::ConnUdpListenOption => "UDP Dinle (0.0.0.0:14550)",
        Key::ConnUdpSendOption => "UDP Gönder (192.168.4.1:14550)",
        Key::ConnTcpClientOption => "TCP İstemci (127.0.0.1:5760)",
        Key::ConnSavedProfiles => "Kayıtlı Profiller",
        Key::ConnSelectPortTooltip => "Bağlantı portu seçin",
        Key::ConnPortAutopilot => "Otopilot",
        Key::ConnPortRadio => "Radyo",
        Key::ConnPortSerial => "Seri",
        Key::ConnErrNoPort => "Bağlanacak uygun seri port veya otopilot bulunamadı",
        Key::ConnErrProfileNotFound => "Seçilen bağlantı profili bulunamadı",
        Key::ConnErrEmptyAddress => "Adres alanı boş olamaz",
        Key::ConnErrInvalidHostPort => "Geçersiz host:port biçimi (örnek: 0.0.0.0:14550)",
        Key::ConnErrInvalidPortRange => "Port 1-65535 arasında geçerli bir sayı olmalıdır",
        Key::ConnErrPortZero => "Port numarası 0 olamaz",

        // Confirm dialog
        Key::ActionDisconnect => "Bağlantıyı kes",
        Key::ActionResetLayout => "Varsayılana dön",
        Key::ActionDisablePlugin => "Devre dışı bırak",
        Key::ActionLand => "İniş",
        Key::ActionPause => "Duraklat",
        Key::PropellerWarning => "Pervanelerin çevresinde kimse olmadığından emin olun",
        Key::TargetAltitudeLabel => "Hedef irtifa (1 – 120 m)",
        Key::TargetAltitudeUnitHint => "metre (1 – 120 m)",
        Key::ArmBlockersHeader => "Arm engelleri:",
        Key::ArmBlockersFooter => "Güvenlik engelleri nedeniyle işlem engellendi.",
        Key::VehicleRejectedHeader => "Araç reddetti (Pre-arm kontrolleri):",
        Key::SlideBlocked => "Engellendi",
        Key::SlideToConfirm => "Kaydırarak onayla",
        Key::SlideKeyboardHint => "Klavyeden: Enter veya Boşluk tuşuna 1,5 sn basılı tutun",

        // Messages drawer
        Key::MessagesClearAll => "Tümünü Temizle",
        Key::MessagesDismissAlert => "Bu uyarıyı kapat",
        Key::MessagesFilterAll => "Tümü",
        Key::MessagesFilterCrit => "Kritik",
        Key::MessagesFilterWarn => "Uyarı",
        Key::MessagesFilterInfo => "Bilgi",
        Key::MessagesEmpty => "Henüz olay veya mesaj yok.",
        Key::MessagesEmptyFiltered => "Filtreye uygun mesaj bulunamadı.",
        Key::MessagesSearchHint => "Ara… (ör. PreArm)",
        Key::MessagesResume => "Devam",
        Key::MessagesFreeze => "Dondur",
        Key::MessagesResumeTooltip => "Akışı devam ettir",
        Key::MessagesFreezeTooltip => "Listeyi dondur (okurken kaymasın)",
        Key::MessagesCopied => "Kopyalandı",
        Key::MessagesCopy => "Kopyala",
        Key::MessagesCopyTooltip => "Görünen satırları panoya kopyala",
        Key::MessagesSaveTooltip => "Görünen satırları .txt olarak kaydet",
        Key::MessagesFileFilterText => "Metin",
        Key::MessagesDefaultFilename => "lunaruav-olaylar.txt",
        Key::MessagesFileSaved => "Dosya başarıyla kaydedildi",
        Key::MessagesSourceVehicle => "Araç",
        Key::MessagesLevelDebug => "Ayrıntı",

        // Mode menu
        Key::ModeMenuTitle => "Uçuş modu",
        Key::ModeMenuPrimary => "Sık kullanılan modlar",
        Key::ModeMenuOther => "Diğer modlar",
        Key::ModeHintGuided => "GCS komutlarıyla uçar (Buraya git, kalkış)",
        Key::ModeHintLoiter => "Konumu ve irtifayı GPS ile tutar",
        Key::ModeHintPoshold => "Kumandayla uçar, bırakınca durur",
        Key::ModeHintAltHold => "İrtifayı tutar, konumu tutmaz",
        Key::ModeHintAuto => "Yüklü görevi uçar",
        Key::ModeHintRtl => "Eve döner ve iner",
        Key::ModeHintSmartRtl => "Geldiği yoldan eve döner",
        Key::ModeHintLand => "Bulunduğu yere iner",
        Key::ModeHintBrake => "Hemen durur ve yerinde kalır",
        Key::ModeHintStabilize => "Elle uçuş, sadece denge",
        Key::ModeHintAcro => "Elle akro uçuş (deneyimli pilot)",
        Key::ModeHintCircle => "Bir nokta etrafında döner",
        Key::ModeHintDrift => "Uçak gibi yönlendirmeli elle uçuş",
        Key::ModeHintSport => "Hıza dayalı elle uçuş",
        Key::ModeHintFlip => "Takla atar (tehlikeli)",
        Key::ModeHintAutotune => "PID otomatik ayar uçuşu",
        Key::ModeHintThrow => "Fırlatarak kalkış",
        Key::ModeHintGuidedNogps => "GPS olmadan GCS kontrolü",
        Key::ModeHintFlowhold => "Optik akışla konum tutar",
        Key::ModeHintFollow => "Başka bir aracı takip eder",
        Key::ModeHintZigzag => "Zigzag tarama",
        Key::ModeHintSystemid => "Sistem tanılama (test)",
        Key::ModeHintAutorotate => "Helikopter otorotasyon",
        Key::ModeHintAutoRtl => "Görev sonunda eve dönüş",
        Key::ModeHintTurtle => "Ters dönmüş aracı çevirir",

        // Login screen
        Key::LoginHidePassword => "Şifreyi gizle",
        Key::LoginShowPassword => "Şifreyi göster",
        Key::LoginBrandSubtitle => "Yer kontrol istasyonu",
        Key::LoginCreateAdminTitle => "İlk yönetici hesabı",
        Key::LoginSignInTitle => "Giriş yap",
        Key::LoginCreateAdminSubtitle => {
            "Kullanıcı girişi açıldı ama henüz hesap yok. Bu hesap diğer kullanıcıları ekler ve tüm komutları gönderebilir."
        }
        Key::LoginSignInSubtitle => "Bu istasyonda kayıtlı kullanıcı adınız ve şifreniz.",
        Key::LoginUsername => "Kullanıcı adı",
        Key::LoginPassword => "Şifre",
        Key::LoginPasswordConfirm => "Şifre (tekrar)",
        Key::LoginCheckUsername => "Kullanıcı adı 3–32 karakter: harf, rakam, . _ -",
        Key::LoginCheckPassword => "Şifre en az 8 karakter",
        Key::LoginCheckMatch => "Şifreler aynı",
        Key::LoginCreateAndSignIn => "Hesabı oluştur ve giriş yap",
        Key::LoginSignInButton => "Giriş yap",
        Key::LoginForgotPassword => "Şifrenizi unuttuysanız istasyon yöneticisine başvurun.",
        Key::LoginPasswordsMismatch => "Şifreler aynı değil",

        // Roles
        Key::RoleAdmin => "Yönetici",
        Key::RoleModerator => "Moderatör",
        Key::RoleViewer => "Seyirci",

        // Settings
        Key::SettingsTitle => "Ayarlar",
        Key::SettingsTabChangePassword => "Şifremi değiştir",
        Key::SettingsTabAbout => "Hakkında",
        Key::SettingsTabGeneral => "Genel",
        Key::SettingsTabProfiles => "Bağlantı profilleri",
        Key::SettingsTabKeys => "İmza anahtarları",
        Key::SettingsTabMap => "Harita",
        Key::SettingsTabVideo => "Video",
        Key::SettingsTabJoystick => "Joystick",
        Key::SettingsTabRtk => "RTK",
        Key::SettingsTabShare => "Paylaşım",
        Key::SettingsTabUsers => "Kullanıcılar",
        Key::SettingsGeneralTitle => "Genel ayarlar",
        Key::SettingsGeneralSubtitle => {
            "Arayüz teması, ölçü birimleri ve sesli bildirim parametreleri"
        }
        Key::SettingsGroupAppearance => "Görünüm",
        Key::SettingsThemeLabel => "Tema",
        Key::SettingsThemeDesc => "Kontrol odasında koyu, güneş altında açık tema",
        Key::SettingsThemeLight => "Açık",
        Key::SettingsThemeDark => "Koyu",
        Key::SettingsLangLabel => "Dil / Language",
        Key::SettingsLangDesc => "Arayüz dili anında değişir",
        Key::SettingsPanelOpacityLabel => "Panel saydamlığı",
        Key::SettingsPanelOpacityDesc => {
            "Uçuş ekranında harita üzerindeki panellerin opaklığı (%40–%100)"
        }
        Key::SettingsReduceMotionLabel => "Animasyonları azalt",
        Key::SettingsReduceMotionDesc => "Sayfa ve tema geçiş animasyonlarını kapatır",
        Key::SettingsGroupUnits => "Birimler",
        Key::SettingsAltUnitLabel => "İrtifa birimi",
        Key::SettingsAltUnitDesc => {
            "Gösterge panelinde ve görev planında kullanılan yükseklik birimi"
        }
        Key::SettingsAltUnitMeters => "Metre (m)",
        Key::SettingsAltUnitFeet => "Feet (ft)",
        Key::SettingsSpeedUnitLabel => "Hız birimi",
        Key::SettingsSpeedUnitDesc => "Yer hızı ve tırmanma hızı gösterim birimi",
        Key::SettingsGroupAudio => "Sesli uyarılar",
        Key::SettingsVolumeLabel => "Uyarı ses düzeyi",
        Key::SettingsVolumeDesc => "Kritik ve dikkat uyarılarının ses yüksekliği",
        Key::SettingsVolumeTest => "Dene",
        Key::SettingsPluginAlertToastsLabel => "Eklenti uyarılarını ekranda göster",
        Key::SettingsPluginAlertToastsDesc => {
            "Eklentilerden gelen bildirimleri ekranda açılır uyarı olarak gösterir"
        }
        Key::SettingsPluginAlertVoiceLabel => "Eklenti uyarılarını sesli oku (uyarı ve hata)",
        Key::SettingsPluginAlertVoiceDesc => {
            "Uyarı ve hata düzeyindeki eklenti bildirimlerini sesli olarak okur"
        }
        Key::SettingsGroupRecording => "Telemetri kaydı",
        Key::SettingsTlogLabel => "Telemetri kaydı (.tlog)",
        Key::SettingsTlogDesc => "Her bağlantıda ~/.lunaruav/tlogs klasörüne kaydedilir",
        Key::SettingsProfilesSubtitle => {
            "Hızlı bağlantı için sık kullanılan seri port ve ağ adreslerini kaydedin"
        }
        Key::SettingsProfilesAddBtn => "Yeni profil ekle",
        Key::SettingsProfilesNewDefault => "Yeni Profil",
        Key::SettingsProfilesEditTitle => "Profili düzenle",
        Key::SettingsProfilesCreateTitle => "Yeni profil oluştur",
        Key::SettingsProfilesNameLabel => "Profil adı:",
        Key::SettingsProfilesKindLabel => "Bağlantı türü:",
        Key::SettingsProfilesKindUdp => "UDP dinle",
        Key::SettingsProfilesKindUdpOut => "UDP gönder",
        Key::SettingsProfilesKindTcp => "TCP istemci",
        Key::SettingsProfilesKindSerial => "Seri port",
        Key::SettingsProfilesPortLabel => "Port adı:",
        Key::SettingsProfilesAddrLabel => "Ağ adresi:",
        Key::SettingsProfilesBaudLabel => "Baud hızı:",
        Key::SettingsProfilesSavedGroup => "Kayıtlı profiller",
        Key::SettingsProfilesEmpty => {
            "Kayıtlı profil bulunmuyor. Yeni profil eklemek için yukarıdaki butonu kullanın."
        }
        Key::SettingsProfilesDeleteDesc => "Bu bağlantı profili silinecektir.",
        Key::SettingsKeysSubtitle => "MAVLink 2 paket imzalama için gizli anahtarlarınızı yönetin",
        Key::SettingsKeysAddBtn => "Yeni anahtar oluştur",
        Key::SettingsKeysSecurityNotice => {
            "Güvenlik ilkesi: Anahtarlar SHA-256 parmak izi ile listelenir. Gizli anahtar içeriği arayüzde asla gösterilmez ve loglara yazılmaz."
        }
        Key::SettingsKeysCreateTitle => "Yeni imza anahtarı oluştur",
        Key::SettingsKeysNameLabel => "Anahtar adı:",
        Key::SettingsKeysNameHint => "örnek: uav-pilot-1",
        Key::SettingsKeysPassphraseLabel => "Parola (isteğe bağlı):",
        Key::SettingsKeysPassphraseHint => "Boş bırakılırsa rastgele üretilir",
        Key::SettingsKeysCreateSave => "Oluştur ve kaydet",
        Key::SettingsKeysEmptyNameErr => "Anahtar adı boş olamaz",
        Key::SettingsKeysSavedGroup => "Kayıtlı anahtarlar",
        Key::SettingsKeysEmpty => {
            "Kayıtlı imza anahtarı bulunmuyor. Yeni bir anahtar oluşturmak için yukarıdaki butonu kullanın."
        }
        Key::SettingsKeysDeleteDesc => {
            "Bu anahtar kalıcı olarak silinecektir. Araç bu anahtarla imzalanmış paketleri reddedebilir."
        }
        Key::SettingsMapTitle => "Harita ayarları",
        Key::SettingsMapSubtitle => {
            "Varsayılan harita katmanı, araç takibi ve çevrimdışı karo önbelleği"
        }
        Key::SettingsMapGroupDisplay => "Görünüm ve takip",
        Key::SettingsMapDefaultLayerLabel => "Varsayılan harita katmanı",
        Key::SettingsMapDefaultLayerDesc => {
            "Esri World Imagery uydu, OpenStreetMap sokak veya OpenTopoMap arazi"
        }
        Key::SettingsMapLayerSatellite => "Uydu",
        Key::SettingsMapLayerStreet => "Sokak",
        Key::SettingsMapLayerTerrain => "Arazi",
        Key::SettingsMapAutoFollowLabel => "Aracı otomatik takip et",
        Key::SettingsMapAutoFollowDesc => "Uçuş sırasında haritayı araç konumuna odaklı tutar",
        Key::SettingsMapShowTrafficLabel => "ADS-B trafiğini göster",
        Key::SettingsMapShowTrafficDesc => {
            "Haritada yakındaki hava araçlarını ve yakınlık uyarılarını gösterir"
        }
        Key::SettingsMapGroupCache => "Çevrimdışı önbellek",
        Key::SettingsMapTileCacheLabel => "Karo önbelleği",
        Key::SettingsMapTileCacheDesc => "Diskte saklanan çevrimdışı harita karoları",
        Key::SettingsMapClearCache => "Önbelleği temizle",
        Key::SettingsMapCacheCleared => "Önbellek temizlendi",
        Key::SettingsMapGroupOffline => "Çevrimdışı harita",
        Key::SettingsMapOfflinePolicyNotice => {
            "Yalnızca uydu (Esri) katmanı indirilebilir. Sokak (OpenStreetMap) katmanı kullanım politikası gereği yalnızca çevrimiçi kalır."
        }
        Key::SettingsMapOfflineAreaLabel => "Görünür alan",
        Key::SettingsMapOfflineAreaNoBounds => {
            "Uçuş haritası alanı henüz kaydedilmedi — indirmek istediğiniz alanı görmek için önce Uçuş sayfasını açın."
        }
        Key::SettingsMapOfflineZoomRangeLabel => "Yakınlaştırma aralığı",
        Key::SettingsMapOfflineZoomRangeDesc => {
            "İndirilecek yakınlaştırma seviyeleri (en fazla Z17)"
        }
        Key::SettingsMapOfflineZoomMin => "En az",
        Key::SettingsMapOfflineZoomMax => "En fazla",
        Key::SettingsMapOfflineDownloadBtn => "Görünen alanı indir",
        Key::SettingsMapOfflineTooManyTiles => {
            "Tek seferde en fazla 20.000 karo indirilebilir. Yakınlaştırma aralığını daraltın veya daha küçük bir alan seçin."
        }
        Key::SettingsMapOfflineRuntimeUnavailable => {
            "Arka plan indirme çalışma zamanı kullanılamıyor."
        }
        Key::SettingsMapOfflineStoredLabel => "İndirilen harita boyutu",
        Key::SettingsMapOfflineStoredDesc => {
            "Diskte (~/.lunaruav/offline_tiles/esri) saklanan uydu karoları"
        }
        Key::SettingsMapOfflineDeleteBtn => "Çevrimdışı haritayı sil",
        Key::SettingsMapOfflineDeleteTitle => "Çevrimdışı harita silinsin mi?",
        Key::SettingsMapOfflineDeleteDesc => {
            "İndirilen tüm çevrimdışı uydu karoları diskten kalıcı olarak silinecektir."
        }
        Key::SettingsMapOfflineDeletedBadge => "Çevrimdışı harita silindi",
        Key::SettingsVideoSubtitle => "Kamera video akışı ayarları ve canlı bağlantı durumu",
        Key::SettingsVideoGroupStream => "Akış ayarları",
        Key::SettingsVideoEnableLabel => "Kamera görüntüsünü göster",
        Key::SettingsVideoEnableDesc => "Uçuş ekranında canlı video akışını etkinleştirir",
        Key::SettingsVideoUrlLabel => "Video adresi",
        Key::SettingsVideoUrlDesc => {
            "UDP (udp://0.0.0.0:5600) veya RTSP (rtsp://192.168.144.25:8554/main.264)"
        }
        Key::SettingsVideoStatusLabel => "Bağlantı durumu",
        Key::SettingsVideoStatusDesc => {
            "Etkin video akışının anlık çözünürlük ve kare hızı bilgisi"
        }
        Key::SettingsVideoOff => "Kapalı",
        Key::SettingsVideoWaiting => "Video bekleniyor…",
        Key::SettingsVideoStalled => "Video durdu",
        Key::SettingsAboutSubtitle => "LunarUAV Yer Kontrol İstasyonu sürüm ve lisans bilgileri",
        Key::SettingsAboutGroupApp => "Uygulama",
        Key::SettingsAboutAppDesc => {
            "ArduPilot tabanlı insansız hava araçları için modern, güvenli ve hafif yer kontrol istasyonu"
        }
        Key::SettingsAboutGroupComponents => "Bileşenler ve lisanslar",
        Key::SettingsAboutRustStd => "Rust Standart Kitaplığı",
        Key::SettingsAboutWalkers => "walkers (Harita Motoru)",
        Key::SettingsAboutEguiPlot => "egui_plot (Grafik Çizim)",
        Key::SettingsAboutMavlink => "mavlink-rust (MAVLink İletişimi)",
        Key::SettingsAboutPhosphor => "Phosphor Icons (Simge Seti)",
        Key::SettingsAboutMitLicense => "MIT Lisansı",
        Key::SettingsAboutGroupMapSources => "Harita kaynakları ve atıflar",
        Key::SettingsAboutOsmAttr => "(c) OpenStreetMap contributors (ODbL lisansı)",
        Key::SettingsAboutEsriAttr => {
            "Esri, Maxar, Earthstar Geographics ve CBS Kullanıcı Topluluğu"
        }
        Key::SettingsAboutOpenTopoAttr => "(c) OpenTopoMap (CC-BY-SA lisansı)",
        Key::SettingsUsersSubtitle => "Kullanıcı hesapları, yetkiler ve giriş ayarları",
        Key::SettingsUsersAddBtn => "Kullanıcı ekle",
        Key::SettingsUsersGroupSecurity => "Giriş güvenliği",
        Key::SettingsUsersRequireAuthLabel => "Kullanıcı girişini zorunlu yap",
        Key::SettingsUsersRequireAuthDesc => {
            "Uygulama açılışında ve uzaktan erişimde kimlik doğrulama gerektirir"
        }
        Key::SettingsUsersAddFormTitle => "Yeni kullanıcı ekle",
        Key::SettingsUsersUsernameLabel => "Kullanıcı adı:",
        Key::SettingsUsersRoleLabel => "Rol:",
        Key::SettingsUsersPasswordLabel => "Şifre:",
        Key::SettingsUsersPasswordConfirmLabel => "Şifre (tekrar):",
        Key::SettingsUsersRegisteredGroup => "Kayıtlı kullanıcılar",
        Key::SettingsUsersEmpty => "Kayıtlı kullanıcı bulunmuyor.",
        Key::SettingsUsersDeleteDesc => "Bu işlem geri alınamaz.",
        Key::SettingsUsersResetPassword => "Şifre sıfırla",
        Key::SettingsUsersNewPasswordLabel => "Yeni şifre:",
        Key::SettingsUsersRepeatLabel => "Tekrar:",
        Key::SettingsUsersUpdatePassword => "Şifreyi güncelle",
        Key::SettingsChangePwSubtitle => "Hesabınızın yeni şifresini belirleyin",
        Key::SettingsChangePwFallbackUser => "Kullanıcı",
        Key::SettingsChangePwNewLabel => "Yeni şifre",
        Key::SettingsChangePwNewDesc => "Güçlü bir parola girin",
        Key::SettingsChangePwConfirmLabel => "Yeni şifre (tekrar)",
        Key::SettingsChangePwConfirmDesc => "Doğrulamak için şifreyi yeniden yazın",
        Key::SettingsChangePwSuccess => "Şifre başarıyla güncellendi.",

        // RTK
        Key::RtkSubtitle => "NTRIP ağı veya yerel seri baz istasyonu üzerinden RTCM3 düzeltmeleri",
        Key::RtkSourceLabel => "Düzeltme kaynağı",
        Key::RtkSourceDesc => "RTCM3 düzeltme verilerinin alınacağı kaynak türünü seçin",
        Key::RtkSourceNtrip => "NTRIP istemci",
        Key::RtkSourceSerial => "Seri baz istasyonu",
        Key::RtkNtripGroup => "NTRIP bağlantısı",
        Key::RtkHostLabel => "Sunucu adresi",
        Key::RtkHostDesc => "NTRIP caster alan adı veya IP adresi (ör. rtk2go.com)",
        Key::RtkPortLabel => "Port",
        Key::RtkPortDesc => "Varsayılan NTRIP portu 2101",
        Key::RtkMountpointLabel => "Mountpoint",
        Key::RtkMountpointDesc => "Bağlanılacak düzeltme yayın noktası",
        Key::RtkMountpointListBtn => "Mountpoint listesi",
        Key::RtkMountpointFetching => "Alınıyor...",
        Key::RtkMountpointEmpty => "Sunucuda mountpoint bulunamadı.",
        Key::RtkUsernameLabel => "Kullanıcı adı",
        Key::RtkPasswordLabel => "Şifre",
        Key::RtkRememberPasswordLabel => "Şifreyi hatırla",
        Key::RtkSendGgaLabel => "Konumumu gönder (GGA)",
        Key::RtkSendGgaDesc => {
            "VRS istasyonları için araç konumunu 10 sn aralıkla NTRIP sunucusuna iletir"
        }
        Key::RtkSerialGroup => "Seri baz istasyonu",
        Key::RtkSerialPortLabel => "Seri port",
        Key::RtkSerialPortDesc => "u-blox F9P/M8P baz istasyonunun bağlı olduğu COM portu",
        Key::RtkSerialPortSelect => "Port seçin",
        Key::RtkSerialBaudLabel => "Baud hızı",
        Key::RtkSerialBaudDesc => "Baz istasyonu seri iletişim hızı",
        Key::RtkStartBtn => "Başlat",
        Key::RtkStopBtn => "Durdur",
        Key::RtkDisabledNoVehicle => "Önce bir araca bağlanın",
        Key::RtkDisabledNoPermission => "Bu işlem için uçuş kontrol yetkisi gerekir",
        Key::RtkStatusCardTitle => "Canlı RTK durumu",
        Key::RtkStateLabel => "Durum",
        Key::RtkStateStopped => "Durduruldu",
        Key::RtkStateConnecting => "Bağlanılıyor",
        Key::RtkStateStreaming => "Akış aktif",
        Key::RtkStateError => "Hata",
        Key::RtkDataRateLabel => "Veri hızı",
        Key::RtkTotalBytesLabel => "Toplam veri",
        Key::RtkDroppedLabel => "Düşürülen (>720 B)",
        Key::RtkRtcmTypesLabel => "RTCM mesaj türleri",
        Key::RtkVehicleFixLabel => "Araç GPS durumu",
        Key::RtkFixNoRtk => "RTK yok",
        Key::RtkFixFloat => "RTK Float",
        Key::RtkFixFixed => "RTK Fixed",

        // Navigation
        Key::NavFly => "Uçuş",
        Key::NavFlyHint => "Uçuş ekranı ve harita",
        Key::NavPlan => "Plan",
        Key::NavPlanHint => "Görev ve rota planlama",
        Key::NavSetup => "Kurulum",
        Key::NavSetupHint => "Araç kalibrasyonu ve donanım kurulumu",
        Key::NavParams => "Param.",
        Key::NavParamsHint => "Araç parametreleri",
        Key::NavAnalysis => "Analiz",
        Key::NavAnalysisHint => "MAVLink mesaj inceleyici ve grafik",
        Key::NavSimulation => "Simülasyon",
        Key::NavSimulationHint => "Yerleşik ArduPilot SITL simülasyonu",
        Key::NavPlugins => "Eklenti",
        Key::NavPluginsHint => "Yüklü eklentiler",
        Key::NavSettingsHint => "Uygulama ayarları",

        // Map view
        Key::MapZoomOut => "Uzaklaştır",
        Key::MapZoomIn => "Yakınlaştır",
        Key::MapCenter => "Ortala",
        Key::MapCenterTooltip => "Haritayı araca ortala",
        Key::MapNoVehiclePos => "Araç konumu yok",

        // ADS-B traffic
        Key::TrafficCallsign => "Çağrı adı",
        Key::TrafficIcao => "ICAO",
        Key::TrafficAltitude => "İrtifa",
        Key::TrafficSpeed => "Hız",
        Key::TrafficDistance => "Mesafe",
        Key::TrafficSquawk => "Squawk",
        Key::TrafficThreatWarn => "Yakınlık uyarısı",
        Key::TrafficThreatDanger => "Yakınlık tehlikesi",
        Key::FlyTrafficTitle => "Hava trafiği",
        Key::FlyTrafficCloseTooltip => "Trafik listesini kapat",
        Key::FlyTrafficCenterTooltip => "Haritayı hedefe ortala",

        // Fly page & widgets
        Key::FlyModeFallback => "Mod",
        Key::FlyConnectFirst => "Önce araca bağlanın",
        Key::FlySendingCommand => "Komut gönderiliyor…",
        Key::FlyNotArmed => "Araç arm değil",
        Key::FlyVehicleTitle => "Araç",
        Key::FlyExpand => "Genişlet",
        Key::FlyCollapse => "Daralt",
        Key::FlyStatusLabel => "Durum",
        Key::FlyPositionLabel => "Konum",
        Key::FlyArm => "Arm",
        Key::FlyDisarm => "Disarm",
        Key::FlyTakeoff => "Kalkış",
        Key::FlyMission => "Görev",
        Key::FlySelectModeTooltip => "Uçuş modunu seçin",
        Key::FlyToolsArmBtn => "ARM",
        Key::FlyToolsArmHint => "Arm / Disarm",
        Key::FlyToolsTakeoffHint => "Kalkış",
        Key::FlyToolsLandHint => "İniş",
        Key::FlyToolsRtlHint => "RTL (Eve dönüş)",
        Key::FlyToolsMissionHint => "Görev başlat",
        Key::FlyToolsPauseHint => "Duraklat (Brake)",
        Key::FlyToolsModeHint => "Uçuş modu değiştir",
        Key::FlyToolsN2Tooltip => "Komutlar bir sonraki aşamada (N2)",
        Key::FlyArmedLayoutSaved => "Araç arm edildi; düzen kaydedildi",
        Key::FlyStartMissionTitle => "Görevi Başlat",
        Key::FlyArmVehicleTitle => "Aracı Arm Et",
        Key::FlyArmVehicleConsequence => {
            "Motorlar dönmeye başlayacak ve araç uçuşa hazır hale gelecek."
        }
        Key::FlyLayoutSaved => "Düzen kaydedildi",
        Key::FlyDisarmAirTitle => "Uçuş Sırasında Disarm",
        Key::FlyDisarmAirConsequence => {
            "DİKKAT: Araç havadayken motorlar durdurulacak! Araç düşebilir."
        }
        Key::FlyDisarmConsequence => "Motorlar durdurulacak.",
        Key::FlyTakeoffTitle => "Kalkış Yap",
        Key::FlyTakeoffConsequence => {
            "Araç hedeflenen irtifaya tırmanacak ve Loiter/Guided modunda bekleyecek."
        }
        Key::FlyLandConsequence => "Araç bulunduğu noktaya iniş yapacak.",
        Key::FlyRtlTitle => "RTL (Eve Dönüş)",
        Key::FlyRtlConsequence => "Araç kalkış noktasına (Home) dönecek ve iniş yapacak.",
        Key::FlyMissionCheckCmd => "Görev Kontrolü",
        Key::FlyCheckingMissionToast => "Araçtaki görev kontrol ediliyor…",
        Key::FlyPermissionDenied => "Bu işlem için yetkiniz yok",
        Key::FlyNoVehicleConnected => "Bağlı araç yok",
        Key::FlyPauseTitle => "Aracı Duraklat (BRAKE)",
        Key::FlyPauseConsequence => {
            "Araç olduğu yerde duracak ve pozisyonunu koruyacak (BRAKE modu)."
        }
        Key::FlyModeCmd => "Mod",
        Key::FlyGotoRequiresGuided => {
            "Buraya git için araç GUIDED modunda ve havada olmalı (Kalkış: GUIDED -> Arm -> Kalkış)."
        }
        Key::FlyGotoTitle => "Buraya Git",
        Key::FlyGotoRoiHere => "Buraya bak (ROI)",
        Key::FlyClearRoi => "ROI'yi kaldır",
        Key::FlyMapNoVehicle => "Bağlı araç yok",
        Key::FlyMapPermissionDenied => "Yetki yok (Uçuş Kontrolü gerekir)",
        Key::FlyDiffMissionTitle => "Araçtaki görev farklı",
        Key::FlyDiffMissionDesc => {
            "Araçtaki görev ile plan sayfasındaki taslağınız birbirinden farklı:"
        }
        Key::FlyDiffOnVehicle => "Araçta:",
        Key::FlyDiffInDraft => "Taslakta:",
        Key::FlyDiffWhichPrompt => "Hangi görevi başlatmak istersiniz?",
        Key::FlyDiffUploadAndStart => "Taslağı yükle ve başlat",
        Key::FlyDiffStartVehicle => "Araçtakini başlat",
        Key::FlyStartMissionCmd => "Görev Başlat",
        Key::FlyVehicleMissionUnknown => "Araçtaki görev bilinmiyor",
        Key::FlyDraftNotUploaded => "Plan taslağı araca yüklenmedi",
        Key::FlyCannotEditArmed => "Araç arm durumundayken düzenlenemez",
        Key::FlyEditScreenTooltip => "Ekranı düzenle",

        // Instrument panel
        Key::InstAttitudeTitle => "Yapay ufuk",
        Key::InstCompassTitle => "Pusula",
        Key::InstFlightDisplayTitle => "Uçuş Göstergesi",
        Key::InstRelAltitude => "Bağıl irtifa",
        Key::InstGroundspeed => "Yer hızı",
        Key::InstHomeDistance => "Home mesafesi",
        Key::InstFlightTime => "Uçuş süresi",
        Key::InstClimbRate => "Tırmanma",
        Key::InstSystemHealthTitle => "Sistem Sağlığı",
        Key::InstStatusWarn => "Dikkat",
        Key::InstStatusCrit => "Kritik",
        Key::InstMessagesTitle => "Mesajlar",
        Key::InstOpenMessagesTooltip => "Mesajlar ve güvenlik uyarıları penceresini aç",
        Key::InstNoMessages => "Henüz mesaj yok.",
        Key::InstCompassNorth => "K",
        Key::InstCompassEast => "D",
        Key::InstCompassSouth => "G",
        Key::InstCompassWest => "B",

        // Dashboard & Editor
        Key::DashVideoDisabledHint => "Video ayarlardan etkinleştirilmedi",
        Key::DashTeknofestHint => "TEKNOFEST düzen profilinde görünür",
        Key::DashTestFlightHint => "Test uçuşu düzen profilinde görünür",
        Key::DashVideoOff => "Video kapalı",
        Key::DashVideoShrink => "Küçült",
        Key::DashVideoExpand => "Büyüt",
        Key::DashTeknofestTitle => "Teknofest görevi",
        Key::DashTargetWaypoint => "Hedef Nokta:",
        Key::DashRemainingDist => "Kalan Mesafe:",
        Key::DashNoMissionUploaded => "Araçta yüklü görev bulunmuyor",
        Key::DashTestTelemetryTitle => "Test uçuşu telemetrisi",
        Key::DashEkfVibration => "EKF & Titreşim",
        Key::DashEkfNormal => "EKF Normal",
        Key::DashEkfWarning => "EKF Uyarısı",
        Key::DashGpsStatus => "GPS Durumu",
        Key::DashLinkStats => "Bağlantı İstatistikleri",
        Key::DashPower => "Güç",
        Key::DashEventLogTitle => "Olay Kaydı",
        Key::DashLogFilterAll => "Hepsi",
        Key::DashNoEvents => "Kayıt yok",
        Key::WidgetMap => "Harita",
        Key::WidgetVehicle => "Araç",
        Key::WidgetAttitude => "Yapay ufuk",
        Key::WidgetCompass => "Pusula",
        Key::WidgetFlightValues => "Uçuş göstergesi",
        Key::WidgetSystemHealth => "Sistem sağlığı",
        Key::WidgetMessages => "Mesajlar",
        Key::WidgetVideo => "Video",
        Key::WidgetCamera => "Kamera",
        Key::WidgetTeknofestMission => "Teknofest görevi",
        Key::WidgetTestFlightTelemetry => "Test uçuşu telemetrisi",
        Key::WidgetTestFlightLog => "Test uçuşu günlüğü",
        Key::DashCameraTitle => "Kamera ve Gimbal",
        Key::DashCameraTakePhoto => "Fotoğraf çek",
        Key::DashCameraPhotoCount => "Fotoğraf",
        Key::DashCameraTriggerDistLabel => "Tetikleme (m)",
        Key::DashCameraTriggerOn => "Aç",
        Key::DashCameraTriggerOff => "Kapat",
        Key::DashCameraGimbalAttitude => "Gimbal",
        Key::DashCameraPitchLabel => "Eğim",
        Key::DashCameraYawLabel => "Yaw",
        Key::DashCameraGimbalNeutral => "Nötr",
        Key::DashCameraGimbalRc => "RC",
        Key::DashCameraGimbalApply => "Uygula",
        Key::DashCameraDisabledNoVehicle => "Komutlar için araç bağlantısı gerekli",
        Key::DashCameraDisabledNoPerm => "Bu işlem için Uçuş Kontrolü yetkisi gerekir",
        Key::KpiLabelMode => "Mod",
        Key::KpiLabelBattery => "Batarya",
        Key::KpiLabelGps => "GPS",
        Key::KpiLabelEkf => "EKF",
        Key::KpiLabelLink => "Link",
        Key::KpiLabelAltSpeed => "İrtifa·Hız",
        Key::EditorTitle => "Ekranı düzenle",
        Key::EditorResetTitle => "Varsayılana Dön",
        Key::EditorResetConsequence => {
            "Tüm görünümler ve üst şerit kartları fabrika varsayılanına sıfırlanacak."
        }
        Key::EditorDone => "Bitti",
        Key::EditorDefaultRestored => "Varsayılan düzen geri yüklendi",
        Key::EditorViewNew => "Yeni",
        Key::EditorViewDuplicate => "Çoğalt",
        Key::EditorViewRename => "Adlandır",
        Key::EditorMinOneView => "En az bir görünüm kalmalıdır",
        Key::EditorDeleteViewTitle => "Görünümü Sil",
        Key::EditorExport => "Dışa aktar",
        Key::EditorDefaultExportFile => "gorunum.json",
        Key::EditorJsonFilter => "JSON Düzeni",
        Key::EditorImport => "İçe aktar",
        Key::EditorViewImported => "Görünüm içe aktarıldı",
        Key::EditorMinOneKpi => "En az bir kart seçili kalmalıdır",
        Key::EditorMoveDown => "Aşağı taşı",
        Key::EditorMoveUp => "Yukarı taşı",
        Key::EditorSectionView => "1. Görünüm",
        Key::EditorSectionViewHelp => "Görünüm seçin, çoğaltın veya dışa aktarın",
        Key::EditorViewNewTip => "Yeni görünüm oluştur",
        Key::EditorViewDuplicateTip => "Seçili görünümü çoğalt",
        Key::EditorViewRenameTip => "Seçili görünümü yeniden adlandır",
        Key::EditorViewDeleteTip => "Seçili görünümü sil",
        Key::EditorViewExportTip => "Görünümü JSON dosyası olarak dışa aktar",
        Key::EditorViewImportTip => "JSON dosyasından görünüm içe aktar",
        Key::EditorSectionPanels => "2. Bu görünümdeki paneller",
        Key::EditorSectionPanelsHelp => "Göz: göster/gizle · Çöp: kaldır",
        Key::EditorHidePanel => "Gizle",
        Key::EditorShowPanel => "Göster",
        Key::EditorRemovePanel => "Kaldır",
        Key::EditorPanelRequiredTooltip => "Bu panel zorunlu",
        Key::EditorSectionAddPanel => "3. Panel ekle",
        Key::EditorSectionAddPanelHelp => "Tıkla, haritanın ortasına eklenir",
        Key::EditorSectionKpi => "4. Üst şerit kartları",
        Key::EditorSectionKpiHelp => "Üst telemetri çubuğunda gösterilecek kartlar",
        Key::EditorCanvasHint => "Sürükle: taşı · Sağ alt köşe: boyutlandır · Bitti: kaydet",

        // Analysis
        Key::AnalysisTitle => "Analiz",
        Key::AnalysisSubtitle => {
            "MAVLink mesaj inceleme, canlı telemetri grafikleri ve uçuş kayıtları"
        }
        Key::AnalysisTabInspector => "MAVLink denetleyici",
        Key::AnalysisTabPlot => "Canlı grafik",
        Key::AnalysisTabLogCharts => "Log grafikleri",
        Key::AnalysisTabReplay => "Uçuş tekrarı",
        Key::AnalysisTabLogs => "Uçuş kayıtları",
        Key::AnalysisTabFiles => "Dosyalar",
        Key::AnalysisTabLogbook => "Uçuş defteri",
        Key::LogbookStatFlights => "Uçuş sayısı",
        Key::LogbookStatTotalTime => "Toplam süre",
        Key::LogbookStatLongest => "En uzun uçuş",
        Key::LogbookStatMaxAlt => "Maks irtifa",
        Key::LogbookStatMaxDist => "Maks uzaklık",
        Key::LogbookStatTotalPath => "Toplam yol",
        Key::LogbookStatTotalMah => "Harcanan mAh",
        Key::LogbookFilterAll => "Tümü",
        Key::LogbookFilter7d => "Son 7 gün",
        Key::LogbookFilter30d => "Son 30 gün",
        Key::LogbookFilterAllSysids => "Tüm araçlar",
        Key::LogbookFilterSysidLabel => "Araç:",
        Key::LogbookExportBtn => "CSV dışa aktar",
        Key::LogbookCsvFilter => "CSV Dosyası",
        Key::LogbookDefaultExportFile => "ucus-defteri.csv",
        Key::LogbookExportedBadge => "Dışa aktarıldı",
        Key::LogbookRefreshBtn => "Yenile",
        Key::LogbookColNo => "#",
        Key::LogbookColDate => "Tarih",
        Key::LogbookColDuration => "Süre",
        Key::LogbookColMaxAlt => "İrtifa",
        Key::LogbookColMaxDist => "Uzaklık",
        Key::LogbookColPath => "Yol",
        Key::LogbookColMaxSpeed => "Hız",
        Key::LogbookColBattery => "Batarya",
        Key::LogbookColMinVolt => "Min V",
        Key::LogbookColMah => "mAh",
        Key::LogbookColModes => "Modlar",
        Key::LogbookColNote => "Not",
        Key::LogbookNoteConnLost => "Bağlantı koptu",
        Key::LogbookEmptyNoPluginTitle => "Uçuş Defteri eklentisi (ucus-defteri) kurulu değil",
        Key::LogbookEmptyNoPluginDesc => {
            "Uçuş Defteri (ucus-defteri), her uçuşun süresini, en yüksek irtifasını, mesafesini, yolunu ve batarya tüketimini otomatik olarak ucus-defteri.csv dosyasına kaydeder. Kurmak için release sayfasındaki eklenti zip paketini ~/.lunaruav/plugins/ (Windows'ta %USERPROFILE%\\.lunaruav\\plugins\\) içine açın ve uygulamayı yeniden başlatın."
        }
        Key::LogbookEmptyNoFlightsTitle => {
            "Henüz kayıtlı uçuş yok. Araç arm edilip uçtuğunda burada görünür."
        }
        Key::LogbookEmptyNoMatchTitle => "Seçili filtreyle eşleşen uçuş yok.",
        Key::LogbookResetFiltersBtn => "Filtreyi sıfırla",
        Key::AnalysisSearchPlaceholder => "Mesaj adı veya ID ara…",
        Key::AnalysisClearSearch => "Aramayı temizle",
        Key::AnalysisSortName => "Ad",
        Key::AnalysisInspectorDisconnected => {
            "Araç bağlı değil. MAVLink mesajları bağlandığınızda burada listelenir."
        }
        Key::AnalysisInspectorEmpty => "Henüz MAVLink mesajı alınmadı.",
        Key::AnalysisInspectorNoMatch => "Aramayla eşleşen mesaj bulunamadı.",
        Key::AnalysisInspectorSelectPrompt => {
            "Ayrıntıları görmek için soldan bir MAVLink mesajı seçin."
        }
        Key::AnalysisSilentBadge => "Sessiz (>5 s)",
        Key::AnalysisRateLabel => "Oran",
        Key::AnalysisTotalLabel => "Toplam",
        Key::AnalysisLastReceivedLabel => "Son alınan",
        Key::AnalysisRateHistoryTitle => "Hız geçmişi (son 20 örnek)",
        Key::AnalysisNoDecodedFields => "Bu mesaj için çözümlenmiş alan verisi yok.",
        Key::AnalysisLatestFieldsTitle => "Son alınan mesaj alanları",
        Key::AnalysisPlotAltShort => "İrtifa",
        Key::AnalysisPlotSpeedShort => "Hız",
        Key::AnalysisPlotClimbShort => "Tırmanma",
        Key::AnalysisPlotRollShort => "Roll",
        Key::AnalysisPlotPitchShort => "Pitch",
        Key::AnalysisPlotBatteryShort => "Batarya",
        Key::AnalysisPlotLossShort => "Kayıp",
        Key::AnalysisPlotAltLabel => "İrtifa (m)",
        Key::AnalysisPlotSpeedLabel => "Yer hızı (m/s)",
        Key::AnalysisPlotClimbLabel => "Tırmanma (m/s)",
        Key::AnalysisPlotRollLabel => "Roll (°)",
        Key::AnalysisPlotPitchLabel => "Pitch (°)",
        Key::AnalysisPlotBatteryLabel => "Batarya (V)",
        Key::AnalysisPlotLossLabel => "Paket kaybı (%)",
        Key::AnalysisPlotClear => "Temizle",
        Key::AnalysisPlotResume => "Devam et",
        Key::AnalysisPlotPause => "Duraklat",
        Key::AnalysisPlotPausedEmpty => {
            "Canlı grafik duraklatıldı — telemetri çizimini sürdürmek için devam edin."
        }
        Key::AnalysisPlotDisconnectedEmpty => {
            "Canlı telemetri grafiğini görüntülemek için araca bağlanın."
        }
        Key::AnalysisPlotWaitingEmpty => "Araçtan canlı telemetri örnekleri bekleniyor.",
        Key::AnalysisPlotXAxis => "Son 60 saniye (s)",
        Key::AnalysisRuntimeUnavailable => "Tokio çalışma zamanı bulunamadı",
        Key::AnalysisLogsListing => "Listeleniyor…",
        Key::AnalysisLogsFetchBtn => "Log listesini al",
        Key::AnalysisLogsSaveFolder => "Kayıt klasörü:",
        Key::AnalysisLogsPickFolder => "Klasör seç…",
        Key::AnalysisLogsCancelDownload => "İptal et",
        Key::AnalysisLogsDisconnected => "Uçuş kayıtlarını listelemek için araca bağlanın.",
        Key::AnalysisLogsFetching => "Uçuş kayıtları araçtan alınıyor…",
        Key::AnalysisLogsEmptyPrompt => "Araçtaki uçuş kayıtlarını görmek için log listesini alın.",
        Key::AnalysisLogsColId => "Log ID",
        Key::AnalysisLogsColSize => "Boyut",
        Key::AnalysisLogsColTimestamp => "Zaman damgası",
        Key::AnalysisLogsColAction => "İşlem",
        Key::AnalysisLogsDownloading => "İndiriliyor…",
        Key::AnalysisLogsDownload => "İndir",
        Key::AnalysisLogsMethodFtp => "FTP",
        Key::AnalysisLogsMethodClassic => "Klasik (yavaş)",
        Key::AnalysisLogsFtpFallbackNote => "FTP olmadı, klasik yöntemle indiriliyor",
        Key::AnalysisLogsFtpNotSupported => "Araç MAVFTP desteklemiyor",
        Key::AnalysisLogsFtpNotFound => "Log dosyası FTP'de bulunamadı",
        Key::AnalysisLogsFtpCancelled => "İndirme iptal edildi",
        Key::AnalysisBinOpenBtn => "Log aç (.bin)",
        Key::AnalysisBinFileFilter => "DataFlash Kaydı",
        Key::AnalysisBinRecentPlaceholder => "Kayıtlı .bin seçin…",
        Key::AnalysisBinNoSavedFiles => "Kayıtlı .bin dosyası yok",
        Key::AnalysisBinRefreshTooltip => "Kayıt klasörünü yenile",
        Key::AnalysisBinOpenInCharts => "Grafikte aç",
        Key::AnalysisBinEmptyTitle => "Henüz bir DataFlash log dosyası açılmadı.",
        Key::AnalysisBinEmptyDesc => {
            "Üstten bir .bin dosyası açın veya indirilen kayıtlardan seçin."
        }
        Key::AnalysisBinSearchPlaceholder => "Mesaj veya alan ara…",
        Key::AnalysisBinPresetVibration => "Titreşim",
        Key::AnalysisBinPresetBattery => "Batarya",
        Key::AnalysisBinPresetGps => "GPS",
        Key::AnalysisBinPresetEkf => "EKF",
        Key::AnalysisBinPresetAltitude => "Yükseklik",
        Key::AnalysisBinPresetAttitude => "Tutum",
        Key::AnalysisBinClearSeries => "Seçimi temizle",
        Key::AnalysisBinMaxSeriesTooltip => "Aynı anda en fazla 6 seri seçilebilir",
        Key::AnalysisBinSummaryDuration => "Süre",
        Key::AnalysisBinSummaryMessages => "Mesaj",
        Key::AnalysisBinSummaryMaxVibe => "Maks titreşim",
        Key::AnalysisBinSummaryMinVolt => "Min batarya",
        Key::AnalysisBinSummaryErrs => "ERR",
        Key::AnalysisBinMessagesToggle => "Mesajlar",
        Key::AnalysisBinNoMessagesText => "Bu kayıtta MSG / STATUSTEXT mesajı yok.",
        Key::AnalysisBinSelectSeriesHint => {
            "Grafik çizmek için soldan alan seçin veya bir ön ayar tıklayın."
        }
        Key::AnalysisBinXAxis => "Zaman (s)",
        Key::AnalysisBinNoMatchingMsgs => "Eşleşen mesaj bulunamadı.",
        Key::AnalysisBinInstanceLabel => "Örnek:",
        Key::AnalysisReplayOpenBtn => "Tlog aç",
        Key::AnalysisReplayFileFilter => "Telemetri Kaydı (.tlog)",
        Key::AnalysisReplayRecentPlaceholder => "Kayıtlı .tlog seçin…",
        Key::AnalysisReplayNoSavedFiles => "~/.lunaruav/tlogs klasöründe kayıt yok",
        Key::AnalysisReplayRefreshTooltip => "Klasörü yenile",
        Key::AnalysisReplayBadge => "TEKRAR — canlı değil",
        Key::AnalysisReplayEmptyTitle => "Tekrar oynatmak için bir .tlog dosyası açın",
        Key::AnalysisReplayEmptyDesc => {
            "Her bağlantıda kaydedilen telemetri dosyalarını harita ve göstergelerle izleyin."
        }
        Key::AnalysisReplayNoValidPackets => {
            "Bu dosyada geçerli MAVLink telemetri paketi bulunamadı."
        }
        Key::AnalysisReplayFitTrack => "Rotayı sığdır",
        Key::AnalysisReplayNoTrack => "Bu kayıtta GPS konum verisi yok",
        Key::AnalysisReplayPlay => "Oynat",
        Key::AnalysisReplayPause => "Duraklat",
        Key::AnalysisReplayValuesTitle => "Uçuş değerleri",
        Key::AnalysisReplayModeLabel => "Mod",
        Key::AnalysisReplayAltLabel => "Bağıl irtifa",
        Key::AnalysisReplaySpeedLabel => "Yer hızı",
        Key::AnalysisReplayClimbLabel => "Tırmanma",
        Key::AnalysisReplayHeadingLabel => "Yön",
        Key::AnalysisReplayBatteryLabel => "Batarya",
        Key::AnalysisReplayGpsLabel => "GPS",
        Key::AnalysisReplayMessagesTitle => "Araç mesajları",
        Key::AnalysisReplayNoMessages => "Bu ana kadar mesaj yok",
        Key::EventsTitle => "Olaylar",
        Key::EventsEmpty => "Olay bulunamadı",
        Key::EventModeChange => "Mod değişimi",
        Key::EventArmed => "Arm",
        Key::EventDisarmed => "Disarm",
        Key::EventVibration => "Titreşim",
        Key::EventVoltageDrop => "Voltaj düşüşü",
        Key::EventEkfLaneSwitch => "EKF şerit değişimi",
        Key::EventEkfVariance => "EKF sapması",
        Key::EventLinkLoss => "Bağlantı kopması",
        Key::EventFailsafe => "Failsafe / hata",

        // Simulation
        Key::SimErrLatNan => "Enlem geçerli bir sayı olmalı",
        Key::SimErrLonNan => "Boylam geçerli bir sayı olmalı",
        Key::SimErrAltNan => "İrtifa geçerli bir sayı olmalı",
        Key::SimErrHeadingNan => "Yön açısı geçerli bir sayı olmalı",
        Key::SimErrPortRange => "Port 1 ile 65535 arasında olmalı",
        Key::SimErrLatRange => "Enlem -90 ile 90 arasında olmalı",
        Key::SimErrLonRange => "Boylam -180 ile 180 arasında olmalı",
        Key::SimErrAltRange => "İrtifa -500 ile 10000 m arasında olmalı",
        Key::SimErrHeadingInvalid => "Yön açısı geçerli olmalı",
        Key::SimTitle => "Simülasyon",
        Key::SimSubtitle => {
            "ArduPilot SITL sanal aracını başlatın ve yerel ağdaki ekip arkadaşlarınızla paylaşın"
        }
        Key::SimSetupTitle => "Simülasyon kur",
        Key::SimVehicleTypeLabel => "Araç tipi",
        Key::SimFrameLabel => "Çerçeve",
        Key::SimChannelLabel => "Sürüm",
        Key::SimChannelStable => "Kararlı",
        Key::SimChannelDev => "Geliştirici",
        Key::SimLockedWhileRunning => "Simülasyon çalışırken değiştirilemez",
        Key::SimReadyCached => "Hazır (önbellekte)",
        Key::SimDownloadOnLaunch => "İlk başlatmada indirilir",
        Key::SimStartLocationLabel => "Başlangıç konumu",
        Key::SimLatLabel => "Enlem",
        Key::SimLonLabel => "Boylam",
        Key::SimAltLabel => "İrtifa (m)",
        Key::SimHeadingLabel => "Yön (°)",
        Key::SimPickFromMap => "Haritadan seç",
        Key::SimPresetTeknofest => "Teknofest alanı",
        Key::SimPresetMapCenter => "Mevcut harita merkezi",
        Key::SimSpeedupLabel => "Hız çarpanı",
        Key::SimLanShareLabel => "Ağda paylaş",
        Key::SimUdpPortLabel => "UDP Port",
        Key::SimEnableLanShareFirst => "Önce Ağda paylaş'ı açın",
        Key::SimLanFirewallNotice => {
            "Ağda paylaş açıldığında Windows güvenlik duvarı ağ izni sorabilir."
        }
        Key::SimStartBtn => "Simülasyonu başlat",
        Key::SimStoppingBtn => "Durduruluyor…",
        Key::SimStoppingTooltip => "SITL kapatılıyor",
        Key::SimStopBtn => "Durdur",
        Key::SimResetBtn => "Sıfırla",
        Key::SimStopFirstTooltip => "Önce simülasyonu durdurun",
        Key::SimNoEepromTooltip => "Sıfırlanacak EEPROM verisi yok",
        Key::SimResetEepromTooltip => "Kayıtlı SITL parametrelerini (EEPROM) sil",
        Key::SimEepromResetNotice => {
            "EEPROM sıfırlandı; sonraki başlatmada varsayılan parametreler yüklenir."
        }
        Key::SimCopterOnlyTooltip => "Yakında — şimdilik yalnızca Copter destekleniyor",
        Key::SimStatusError => "Hata",
        Key::SimStatusErrorDetail => "Simülasyon başlatılamadı veya durdu",
        Key::SimStatusReady => "Hazır",
        Key::SimStatusIdleDetail => "Simülasyon çalışmıyor",
        Key::SimStatusDownloading => "İndiriliyor",
        Key::SimStatusStarting => "Başlatılıyor",
        Key::SimStatusStartingDetail => "ArduCopter SITL açılıyor, bağlantı bekleniyor…",
        Key::SimStatusUnknownVersion => "sürüm bilinmiyor",
        Key::SimStatusRunning => "Çalışıyor",
        Key::SimStatusStopping => "Durduruluyor",
        Key::SimStatusStoppingDetail => "SITL kapatılıyor…",
        Key::SimStatusCardTitle => "Durum ve bağlantı",
        Key::SimConnAddressesLabel => "Bağlantı adresleri",
        Key::SimLinkThisGcs => "Bu GCS",
        Key::SimLinkSitlTcp => "SITL TCP",
        Key::SimNoLanIpFound => "Yerel ağ IPv4 adresi bulunamadı",
        Key::SimLinkLan => "Yerel ağ",
        Key::SimLogTitle => "Simülasyon günlüğü",
        Key::SimLogEmptyTooltip => "Günlük henüz boş",
        Key::SimLogEmptyHint => "Simülasyon başlatıldığında SITL çıktısı burada görünür.",
        Key::SimPickerModalTitle => "Haritadan başlangıç konumu seç",
        Key::SimPickerConfirmBtn => "Konumu seç",
        Key::SimPickerInstructions => {
            "Haritada bir noktaya tıklayarak aracın başlangıç koordinatını belirleyin."
        }

        // Plugins & Remote Access
        Key::RiskLow => "Düşük",
        Key::RiskMedium => "Orta",
        Key::RiskHigh => "Yüksek",
        Key::PermTelemetryRead => "Telemetri verilerini okuyabilir",
        Key::PermParamRead => "Araç parametrelerini okuyabilir",
        Key::PermVehicleCommand => {
            "Araca güvenli uçuş komutu gönderebilir (RTL, İniş, Duraklat, GUIDED git)"
        }
        Key::PermParamWrite => "Araç parametrelerini değiştirebilir (korumalı parametreler hariç)",
        Key::PluginStateRunning => "Çalışıyor",
        Key::PluginStateStarting => "Başlatılıyor",
        Key::PluginStateReady => "Hazır",
        Key::PluginStateCrashed => "Çöktü",
        Key::PluginStateError => "Hata",
        Key::PluginStateDisabled => "Kapalı",
        Key::PluginStateMissingDeps => "Eksik bağımlılık",
        Key::PluginsTitle => "Eklentiler",
        Key::PluginsSubtitle => {
            "Uzantı ve eklenti paketlerini yönetin, izinleri ve bağımlılıkları inceleyin"
        }
        Key::PluginsSearchHint => "Eklenti ara...",
        Key::PluginsFilterRunning => "Çalışan",
        Key::PluginsFilterError => "Hata",
        Key::PluginsFilterStopped => "Durdurulmuş",
        Key::PluginsGroupBuiltIn => "Yerleşik",
        Key::PluginsGroupInstalled => "Kurulu eklentiler",
        Key::PluginsNoneInstalled => "Kurulu eklenti bulunmuyor.",
        Key::PluginsDevGuide => "Geliştirici kılavuzu: docs/PLUGINS.md",
        Key::PluginsSearchPaths => "Arama yolları: plugins/ veya ~/.lunaruav/plugins/",
        Key::PluginsNoMatch => "Filtreyle eşleşen eklenti bulunamadı.",
        Key::PluginsNoneSelected => "Eklenti seçilmedi",
        Key::PluginsSelectPrompt => "Ayrıntıları görüntülemek için soldan bir eklenti seçin.",
        Key::PluginsTabPermissions => "İzinler",
        Key::PluginsTabDependencies => "Bağımlılıklar",
        Key::PluginsTabLogs => "Günlük",
        Key::PluginsTabRules => "Kurallar",
        Key::PluginsTabSettings => "Ayarlar",
        Key::PluginSettingsUnsaved => "Kaydedilmemiş değişiklikler",
        Key::PluginSettingsReloadBtn => "Yeniden yükle",
        Key::PluginSettingsCreateDefaultBtn => "Varsayılanı oluştur",
        Key::PluginSettingsMissingFile => "Dosya henüz yok; eklenti ilk çalıştığında oluşturur.",
        Key::PluginSettingsValidToml => "Geçerli TOML",
        Key::PluginSettingsSaveAndRestartBtn => "Kaydet ve yeniden başlat",
        Key::PluginSettingsSavedNote => "Kaydedildi",
        Key::PluginSettingsAndroidNoRestart => "Android'de eklenti süreci yeniden başlatılamaz",
        Key::PluginRulesAddBtn => "+ Kural ekle",
        Key::PluginRulesResetBtn => "Varsayılanlara dön",
        Key::PluginRulesResetConfirmTitle => "Varsayılan kurallara dönülsün mü?",
        Key::PluginRulesResetConfirmDesc => {
            "Mevcut kurallar silinecek ve kurallar.toml varsayılan kurallarla üzerine yazılacak."
        }
        Key::PluginRulesAutoReloadHint => {
            "Kaydedilen kurallar eklenti tarafından ~5 sn içinde otomatik yüklenir"
        }
        Key::PluginRulesEmpty => "Henüz kural yok. Eklemek için '+ Kural ekle'ye basın.",
        Key::PluginRulesParseFallbackHint => {
            "Dosya ayrıştırılamadı; veri kaybını önlemek için ham metin düzenleyicisi açıldı:"
        }
        Key::PluginRulesArmedOnly => "Sadece havada",
        Key::PluginRulesRepeatLabel => "Tekrar",
        Key::PluginRulesMessageHint => "Uyarı mesajı…",
        Key::PluginRulesNewDefaultMsg => "İrtifa sınırı aşıldı",
        Key::PluginRulesMoveUpTip => "Yukarı taşı",
        Key::PluginRulesMoveDownTip => "Aşağı taşı",
        Key::PluginRulesDeleteTip => "Kuralı sil",
        Key::PluginRulesLevelInfo => "Bilgi",
        Key::PluginRulesLevelWarning => "Uyarı",
        Key::PluginRulesLevelError => "Hata",
        Key::PluginRulesFieldAlt => "İrtifa (m)",
        Key::PluginRulesFieldAltMsl => "MSL İrtifa (m)",
        Key::PluginRulesFieldDistHome => "Eve uzaklık (m)",
        Key::PluginRulesFieldGroundspeed => "Yer hızı (m/s)",
        Key::PluginRulesFieldClimb => "Tırmanma hızı (m/s)",
        Key::PluginRulesFieldSatellites => "Uydu sayısı",
        Key::PluginRulesFieldHdop => "GPS HDOP",
        Key::PluginRulesFieldBatteryPct => "Batarya (%)",
        Key::PluginRulesFieldBatteryVolt => "Batarya gerilimi (V)",
        Key::PluginRulesFieldBatteryCurr => "Batarya akımı (A)",
        Key::PluginRulesFieldEkf => "EKF varyansı",
        Key::PluginsStopBtn => "Durdur",
        Key::PluginsStartBtn => "Başlat",
        Key::PluginsDisabledReason => "Eklenti devre dışı",
        Key::PluginsMissingDepsReason => "Eksik bağımlılıklar nedeniyle başlatılamıyor",
        Key::PluginsDevNotSpecified => "Belirtilmemiş",
        Key::PluginsFieldDeveloper => "Geliştirici",
        Key::PluginsFieldId => "Kimlik",
        Key::PluginsFieldLocation => "Konum",
        Key::PluginsFieldEnabled => "Etkinleştirme",
        Key::PluginsFieldCapabilities => "Yetenekler",
        Key::PluginsNoCapabilities => "Tanımlanmış yetenek yok.",
        Key::PluginsNoPermissions => "Özel bir izin talep edilmedi.",
        Key::PluginsDepsNeeds => "Bu eklentinin ihtiyaçları",
        Key::PluginsDepsNoNeeds => "Bu eklenti başka bir eklentiye ihtiyaç duymuyor.",
        Key::PluginsDepsDependents => "Buna bağımlı olanlar",
        Key::PluginsDepsNoDependents => "Bu eklentiye bağımlı başka eklenti yok.",
        Key::PluginsLogsHeader => "Standart hata çıktısı (son 200 satır)",
        Key::PluginsLogsAutoScroll => "Otomatik kaydır",
        Key::PluginsLogsEmpty => "Bu eklenti henüz günlük çıktısı üretmedi.",
        Key::PluginsDepNotFound => "Bulunamadı",
        Key::RemoteStarting => "Başlatılıyor…",
        Key::RemoteOn => "Açık",
        Key::RemoteOff => "Kapalı",
        Key::RemoteTitle => "Uzaktan erişim",
        Key::RemoteShortDesc => "Hotspot ve yerel ağ üzerinden erişim",
        Key::RemoteDetailDesc => {
            "Hotspot ve aynı yerel ağdaki cihazlar kullanıcı adı ve şifreyle bağlanır."
        }
        Key::RemoteTurnOff => "Kapat",
        Key::RemoteTurnOn => "Aç",
        Key::RemoteAdminOnly => "Yalnız Yönetici",
        Key::RemoteCreateAdminNotice => {
            "Önce Ayarlar > Kullanıcılar'dan bir Yönetici hesabı oluşturun. Uzaktan erişim açılınca bu hesapla giriş yapılır."
        }
        Key::RemoteAccessAddresses => "Erişim adresleri",
        Key::RemoteNoAddressFound => "Ulaşılabilir ağ adresi bulunamadı.",
        Key::RemoteServerStoppedHint => "Sunucu başlatıldığında yerel ağ adresleri burada görünür.",
        Key::RemoteNoClients => "Bağlı kullanıcı yok.",
        Key::RemoteFirewallNotice => {
            "Açılınca kullanıcı girişi zorunlu olur. Windows güvenlik duvarı izin sorabilir."
        }
        Key::RemoteHotspot => "Hotspot",
        Key::RemoteLocalNetwork => "Yerel ağ",
        Key::RemoteAdminRequired => "Bu işlem için Yönetici yetkisi gerekir",
        Key::RemoteNoRuntime => "Çalışma zamanı yok",
        Key::RemoteStoppedAuthDisabled => {
            "Kullanıcı girişi kapatıldığı için uzaktan erişim durduruldu"
        }
        Key::RemoteServerTaskClosed => "Uzaktan erişim başlatılamadı: sunucu görevi kapandı",

        // Drone (Lunar Agent)
        Key::PluginsSectionGcs => "Bu GCS",
        Key::PluginsSectionDroneAgent => "Drone (Lunar Agent)",
        Key::AgentAddressLabel => "Ajan adresi",
        Key::AgentAddressPlaceholder => "192.168.x.x:5800",
        Key::AgentPasswordLabel => "Şifre",
        Key::AgentConnectBtn => "Bağlan",
        Key::AgentReconnectBtn => "Yeniden bağlan",
        Key::AgentConnectingBtn => "Bağlanıyor…",
        Key::AgentStatusConnected => "Bağlı",
        Key::AgentStatusDisconnected => "Bağlı değil",
        Key::AgentRefreshBtn => "Yenile",
        Key::AgentFieldVersion => "Ajan sürümü",
        Key::AgentFieldUptime => "Çalışma süresi",
        Key::AgentFieldVehicle => "Araç",
        Key::AgentFieldPluginsDir => "Eklenti dizini",
        Key::AgentDisconnectedTitle => "Lunar Agent bağlı değil",
        Key::AgentDisconnectedHint => {
            "Görev bilgisayarındaki ajan adresini (host:5800) ve şifreyi girip bağlanın."
        }
        Key::AgentColName => "Ad",
        Key::AgentColVersion => "Sürüm",
        Key::AgentColState => "Durum",
        Key::AgentColActions => "Eylemler",
        Key::AgentCompanionTag => "Görev bilgisayarı",
        Key::AgentModAdminOnly => "Yalnız Moderatör veya Yönetici",
        Key::AgentReadOnlyBadge => "Salt okunur",
        Key::AgentPermissionDenied => "Bu işlem için Moderatör veya Yönetici yetkisi gerekir",
        Key::AgentLoading => "Yükleniyor…",
        Key::AgentPluginStarted => "Başlatıldı",
        Key::AgentPluginStopped => "Durduruldu",
        Key::AgentPluginEnabled => "Etkinleştirildi",
        Key::AgentPluginDisabled => "Devre dışı bırakıldı",
        Key::AgentActionRejected => "Ajan işlemi reddetti",

        // Plan
        Key::PlanCmdWaypoint => "Hedef Nokta (WAYPOINT)",
        Key::PlanCmdTakeoff => "Kalkış (TAKEOFF)",
        Key::PlanCmdLand => "İniş (LAND)",
        Key::PlanCmdRtl => "Eve Dön (RTL)",
        Key::PlanCmdLoiterTime => "Loiter Süre (LOITER_TIME)",
        Key::PlanCmdChangeSpeed => "Hız Değiştir (DO_CHANGE_SPEED)",
        Key::PlanCmdSetRoi => "Kamera Odağı (DO_SET_ROI)",
        Key::PlanCmdCamTriggDist => "Kamera Tetikleme (DO_SET_CAM_TRIGG_DIST)",
        Key::PlanCmdTakePhoto => "Fotoğraf çek (DO_DIGICAM_CONTROL)",
        Key::PlanCmdMountControl => "Gimbal açısı (DO_MOUNT_CONTROL)",
        Key::PlanCmdJump => "Komuta Atla (DO_JUMP)",
        Key::PlanCmdOther => "Diğer",
        Key::PlanAddItemMenuBtn => "Öğe ekle",
        Key::PlanAddItemTakePhoto => "Fotoğraf çek",
        Key::PlanAddItemTriggerDist => "Mesafeyle tetikle",
        Key::PlanAddItemGimbalAngle => "Gimbal açısı",
        Key::PlanAddItemRoi => "ROI",
        Key::PlanTriggerDistLabel => "Tetik mesafesi (m):",
        Key::PlanTriggerOffHint => "0 = tetiklemeyi kapat",
        Key::PlanGimbalPitchLabel => "Eğim (deg):",
        Key::PlanGimbalYawLabel => "Yaw (deg):",
        Key::PlanRoiAltLabel => "ROI irtifası (m):",
        Key::PlanLatLabel => "Enlem:",
        Key::PlanLonLabel => "Boylam:",
        Key::PlanSpeedLabel => "Hız (m/s):",
        Key::PlanHoldTimeLabel => "Bekleme (sn):",
        Key::PlanDoCmdNoPosNote => "Bu komut konumsuz (DO_) çalışır; sırası geldiğinde tetiklenir.",
        Key::PlanBadgePhoto => "Fotoğraf çek",
        Key::PlanBadgeTriggerOff => "Tetikleme kapat",
        Key::PlanBadgeGimbal => "Gimbal açısı",
        Key::PlanBadgeRoi => "ROI",
        Key::PlanRoiMapHint => "Haritadan taşınıp seçilebilir hedef nokta.",
        Key::PlanTabMission => "Görev",
        Key::PlanTabFence => "Geofence",
        Key::PlanTabRally => "Rally",
        Key::PlanTabSurvey => "Alan tarama",
        Key::PlanDefaultAltLabel => "Varsayılan irtifa:",
        Key::PlanOpenBtn => "Aç (.plan)",
        Key::PlanFileLoaded => "Görev dosyası yüklendi",
        Key::PlanSaveBtn => "Kaydet (.plan)",
        Key::PlanFileSaved => "Görev dosyası kaydedildi",
        Key::PlanDownloadBtn => "İndir",
        Key::PlanReadingToast => "Araçtan görev okunuyor…",
        Key::PlanUploadBtn => "Yükle",
        Key::PlanUploadingToast => "Görev araca yükleniyor…",
        Key::PlanClearBtn => "Temizle",
        Key::PlanReadingStatus => "Araçtaki görev okunuyor…",
        Key::PlanReadAgainBtn => "Tekrar oku",
        Key::PlanUnknown => "Bilinmiyor",
        Key::PlanDraftLabel => "Taslak:",
        Key::PlanDraftEmpty => "taslak boş",
        Key::PlanMatchesVehicle => "araçtakiyle aynı",
        Key::PlanNotUploaded => "yüklenmedi",
        Key::PlanOpenVehicleMission => "Araçtaki görevi düzenlemek için aç",
        Key::PlanUploading => "Yükleniyor",
        Key::PlanDownloading => "İndiriliyor",
        Key::PlanSummaryTitle => "Görev özeti",
        Key::PlanDistanceLabel => "Mesafe",
        Key::PlanEstTimeLabel => "Tahmini süre",
        Key::PlanWaypointListTitle => "Waypoint listesi",
        Key::PlanNoWaypointsTitle => "Henüz waypoint eklenmedi.",
        Key::PlanNoWaypointsHint => "Haritaya tıklayarak yeni rota noktaları ekleyin.",
        Key::PlanCommandLabel => "Komut",
        Key::PlanAltitudeLabel => "İrtifa (m):",
        Key::PlanFenceToolsTitle => "Geofence sınır araçları",
        Key::PlanFencePolygon => "Çokgen (Polygon)",
        Key::PlanFenceCircle => "Çember (Circle)",
        Key::PlanFenceInclusion => "Dahil et (içeride kal)",
        Key::PlanFenceExclusion => "Hariç tut (uzak dur)",
        Key::PlanFencePolyHint => {
            "Çokgen için: Haritaya tıklayarak köşe noktalarını belirleyin. Kapatmak için ilk noktaya tıklayın."
        }
        Key::PlanFenceCircleHint => {
            "Çember için: Haritada merkeze tıklayın, ardından yarıçap için ikinci bir noktaya tıklayın."
        }
        Key::PlanFenceDefinedTitle => "Tanımlı sınırlar",
        Key::PlanFenceTagIncl => "Dahil",
        Key::PlanFenceTagExcl => "Hariç",
        Key::PlanFenceClearAll => "Tüm sınırları temizle",
        Key::PlanRallyTitle => "Acil iniş / rally noktaları",
        Key::PlanRallyHint => {
            "Haritaya tıklayarak acil durum toplanma veya iniş noktaları belirleyin."
        }
        Key::PlanRallyDefinedTitle => "Tanımlı rally noktaları",
        Key::PlanRallyClearAll => "Tüm rally noktalarını temizle",
        Key::PlanDangerDialogTitle => "Görev Doğrulama Hatası",
        Key::PlanDangerDialogDesc => {
            "Görev aşağıdaki kritik güvenlik hataları nedeniyle yüklenemez:"
        }
        Key::PlanWarnDialogTitle => "Görev Uyarısı",
        Key::PlanWarnDialogDesc => {
            "Görev aşağıdaki uyarıları içeriyor. Yine de yüklemek istiyor musunuz?"
        }
        Key::PlanClearDialogTitle => "Görevi Temizle",
        Key::PlanClearDialogDesc => "Araçtaki tüm görev ve rota noktaları silinecek. Emin misiniz?",
        Key::PlanClearingToast => "Araçtaki görev temizleniyor…",
        Key::PlanSurveyTitle => "Alan tarama (Survey)",
        Key::PlanSurveyDrawHint => {
            "Poligon köşelerini eklemek için haritaya tıklayın. Kapatmak için ilk noktaya tıklayın."
        }
        Key::PlanSurveyEditHint => {
            "Köşe noktalarını haritada sürükleyerek alanı düzenleyebilirsiniz."
        }
        Key::PlanSurveyClosePolyBtn => "Poligonu kapat",
        Key::PlanSurveyClearPolyBtn => "Alanı temizle",
        Key::PlanSurveyAltitudeLabel => "İrtifa (m)",
        Key::PlanSurveyAngleLabel => "Hat yönü (derece)",
        Key::PlanSurveyFitLongestBtn => "En uzun kenara hizala",
        Key::PlanSurveyModeManual => "Aralık",
        Key::PlanSurveyModeCamera => "Kamera",
        Key::PlanSurveySpacingLabel => "Hat aralığı (m)",
        Key::PlanSurveyTriggerEnable => "Kamera tetikleme",
        Key::PlanSurveyCameraLabel => "Kamera önayarı",
        Key::PlanSurveyFrontOverlapLabel => "Ön bindirme (%)",
        Key::PlanSurveySideOverlapLabel => "Yan bindirme (%)",
        Key::PlanSurveyOvershootLabel => "Taşma / dönüş (m)",
        Key::PlanSurveySpeedEnable => "Uçuş hızı",
        Key::PlanSurveyStatsTitle => "Önizleme özeti",
        Key::PlanSurveyStatLines => "Hat",
        Key::PlanSurveyStatLength => "Uzunluk",
        Key::PlanSurveyStatTime => "Süre",
        Key::PlanSurveyStatPhotos => "Fotoğraf",
        Key::PlanSurveyStatGsd => "GSD",
        Key::PlanSurveyAddBtn => "Göreve ekle",
        Key::PlanSurveyDerivedSpacing => "Hesaplanan aralık",
        Key::PlanSurveyDerivedTrigger => "Tetikleme",

        // Parameters
        Key::ParamsTitle => "Parametreler",
        Key::ParamsSubtitle => "Araç yapılandırma parametrelerini görüntüleyin ve düzenleyin",
        Key::ParamsFailsafeDisconnected => "Failsafe durumu bilinmiyor — araç bağlı değil.",
        Key::ParamsFailsafeIncomplete => {
            "Failsafe durumu bilinmiyor — parametreler araçtan tam indirilince kontrol edilir."
        }
        Key::ParamsFailsafeOk => "Tüm kritik failsafe parametreleri doğru yapılandırılmış.",
        Key::ParamsFailsafeShow => "Göster",
        Key::ParamsFailsafeHide => "Gizle",
        Key::ParamsGotoParam => "Parametreye git",
        Key::ParamsRefreshBtn => "Yeniden indir",
        Key::ParamsRefreshTooltip => "Tüm parametreleri araçtan tekrar çek",
        Key::ParamsLoadBtn => "Dosyadan yükle (.param)",
        Key::ParamsLoadTooltip => "Bir .param dosyasındaki değerleri taslak olarak yükle",
        Key::ParamsDownloadFirstToast => "Önce araçtan parametreleri indirin",
        Key::ParamsFileFilter => "Parametre Dosyası",
        Key::ParamsFileNoDiffToast => "Dosyadaki tüm parametreler araçla aynı",
        Key::ParamsSaveBtn => "Kaydet (.param)",
        Key::ParamsSaveTooltip => "Mevcut parametreleri .param dosyası olarak dışa aktar",
        Key::ParamsNoneToExportToast => "Dışa aktarılacak parametre bulunamadı",
        Key::ParamsCompareBtn => "Karşılaştır",
        Key::ParamsCompareTooltip => "Aracı bir .param dosyası ile karşılaştır",
        Key::ParamsSearchHint => "Ara…",
        Key::ParamsGroupChanged => "Değişenler",
        Key::ParamsGroupFavorites => "Favoriler",
        Key::ParamsGroupProtected => "Korumalı",
        Key::ParamsWriteBtn => "Araca yaz",
        Key::ParamsWritingBtn => "Yazılıyor…",
        Key::ParamsReviewBtn => "Gözden geçir",
        Key::ParamsEmptyDisconnected => {
            "Bağlı araç yok. Parametreleri görüntülemek için lütfen araca bağlanın."
        }
        Key::ParamsEmptyNoParams => {
            "Henüz parametre indirilmedi. 'Yeniden indir' butonuna tıklayın."
        }
        Key::ParamsEmptyNoMatch => "Arama veya filtre kriterine uygun parametre bulunamadı.",
        Key::ParamsColValue => "Değer",
        Key::ParamsColUnits => "Birim",
        Key::ParamsColRange => "Aralık",
        Key::ParamsColDesc => "Açıklama",
        Key::ParamsUnfavTooltip => "Favorilerden çıkar",
        Key::ParamsFavTooltip => "Favorilere ekle",
        Key::ParamsProtectedTooltip => "Kritik parametre: değiştirmek için onay gereklidir.",
        Key::ParamsRevertTooltip => "Değişikliği geri al",
        Key::ParamsWriteOkTooltip => "Araç tarafından doğrulandı ve kaydedildi.",
        Key::ParamsWriteTimeoutTooltip => "Zaman aşımı: araç yanıt vermedi.",
        Key::ParamsSentToast => "Değişiklikler araca gönderildi.",
        Key::ParamsReviewModalTitle => "Bekleyen değişiklikleri gözden geçir",
        Key::ParamsRevertDraftTooltip => "Taslağı geri al",
        Key::ParamsCritWindowTitle => "Kritik Parametre Onayı",
        Key::ParamsCritHeading => "Kritik Parametre Değişikliği",
        Key::ParamsCritDesc => {
            "Değiştirilmek istenen parametreler arasında uçuş güvenliğini doğrudan etkileyen kritik ayarlar bulunmaktadır:"
        }
        Key::ParamsCritConfirmWrite => "Onaylıyorum ve Yaz",
        Key::ParamsDiffSelectAll => "Tümünü seç",
        Key::ParamsDiffClearSel => "Seçimi kaldır",
        Key::ParamsDiffMissingValue => "Yok",
        Key::ParamsDiffConfirmCritical => "Kritik parametreleri yazmayı onayla",
        Key::ParamsDiffAppliedToast => "Seçilen parametreler taslak olarak eklendi",
        Key::ParamsTabList => "Liste",
        Key::ParamsTabTuning => "Ayar",

        // PID Tuning
        Key::TuningEmptyNoParams => {
            "Parametreler araçtan indirildiğinde ayar ekranı burada görünür."
        }
        Key::TuningNoSupportedParams => {
            "Bu araçta desteklenen ArduCopter ayar parametresi bulunamadı."
        }
        Key::TuningCardRollPitch => "Roll / Pitch hız kontrolcüsü",
        Key::TuningLinkRollPitch => "Roll ve Pitch'i birlikte ayarla",
        Key::TuningCardYaw => "Yaw hız kontrolcüsü",
        Key::TuningCardAngle => "Açı (stabilize) kontrolcüsü",
        Key::TuningCardFeel => "Hissiyat ve tepki",
        Key::TuningCardReadOnly => "Salt okunur bilgi",
        Key::TuningReadOnlyNote => "Parametreler sayfasından değiştirilir",
        Key::TuningCardAutoTune => "AUTOTUNE rehberi",
        Key::TuningAutoTuneStep1 => "1. Sakin rüzgar ve açık bir alan seçin.",
        Key::TuningAutoTuneStep2 => "2. Aracı AltHold modunda havada tutun (hover).",
        Key::TuningAutoTuneStep3 => "3. Uçuş modunu AUTOTUNE'a geçirin.",
        Key::TuningAutoTuneStep4 => "4. \"AutoTune: Success\" mesajını bekleyin.",
        Key::TuningAutoTuneStep5 => {
            "5. Ayarları kaydetmek için AUTOTUNE modundayken inin ve disarm edin."
        }
        Key::TuningAutoTuneAxesLabel => "Ayarlanacak eksenler (AUTOTUNE_AXES)",
        Key::TuningAutoTuneAxisRoll => "Roll",
        Key::TuningAutoTuneAxisPitch => "Pitch",
        Key::TuningAutoTuneAxisYaw => "Yaw",
        Key::TuningAutoTuneAxisYawD => "Yaw D",
        Key::TuningAutoTuneAggrLabel => "Agresiflik (AUTOTUNE_AGGR)",
        Key::TuningAutoTuneLogsTitle => "Son AutoTune mesajları",
        Key::TuningAutoTuneNoLogs => "Veri yok",
        Key::TuningParamInputTc => "Tepki yumuşaklığı (düşük = daha keskin)",
        Key::TuningParamAccelR => "Roll maks açısal ivme",
        Key::TuningParamAccelP => "Pitch maks açısal ivme",
        Key::TuningParamAccelY => "Yaw maks açısal ivme",
        Key::TuningUnitCdegS2 => "deg/s² x100",
        Key::TuningGainP => "Oransal kazanç (P)",
        Key::TuningGainI => "İntegral kazanç (I)",
        Key::TuningGainD => "Türev kazanç (D)",
        Key::TuningGainFf => "İleri besleme (FF)",
        Key::TuningRollLabel => "Roll",
        Key::TuningPitchLabel => "Pitch",
        Key::TuningYawLabel => "Yaw",
        Key::TuningRevertBtn => "Geri al",
        Key::TuningRestoreBackupBtn => "Yedeğe dön",
        Key::TuningDisarmFirst => "Disarm edin",
        Key::TuningArmedWarning => {
            "Araç armed durumda: parametre yazma devre dışı (önce disarm edin)."
        }
        Key::TuningStatusPending => "Bekliyor…",
        Key::TuningStatusWritten => "Yazıldı",
        Key::TuningConfirmTitle => "Ayar değişikliklerini araca yaz",
        Key::TuningLargeChangeBadge => "Büyük değişiklik",
        Key::TuningLargeChangeNote => {
            "Bazı değişiklikler araç değerinin 2 katından büyük veya yarısından küçük."
        }
        Key::TuningProtectedRefused => "Korumalı parametre bu ekrandan yazılamaz",
        Key::TuningBackupModalTitle => "Ayar yedeğini yükle",
        Key::TuningBackupEmpty => "Henüz kayıtlı ayar yedeği bulunmuyor.",
        Key::TuningBackupHint => {
            "Seçilen yedek taslak olarak yüklenir; araca yazmak için 'Araca yaz' butonuna basın."
        }
        Key::TuningBackupLoadBtn => "Yükle",
        Key::TuningBackupLoadedToast => "Yedek taslak olarak yüklendi",
        Key::TuningWriteStartedToast => "Değişiklikler sırayla araca yazılıyor…",
        Key::TuningWriteAllOkToast => "Tüm ayar değişiklikleri doğrulandı",

        // Setup & Illustrations
        Key::SetupStepTitleFirmware => "Firmware",
        Key::SetupStepTitleFrame => "Çerçeve",
        Key::SetupStepTitleAccel => "İvmeölçer",
        Key::SetupStepTitleLevel => "Seviye & sensörler",
        Key::SetupStepTitleCompass => "Pusula",
        Key::SetupStepTitleRc => "Kumanda",
        Key::SetupStepTitleFlightModes => "Uçuş modları",
        Key::SetupStepTitleBattery => "Güç & batarya",
        Key::SetupStepTitleServoOutputs => "Servo çıkışları",
        Key::SetupStepTitleFailsafe => "Failsafe",
        Key::SetupStepTitleMotorTest => "Motor testi",
        Key::SetupStepTitleEsc => "ESC",
        Key::SetupStepDescFirmware => "Otopilot kartına ArduPilot yazılımını yükleyin",
        Key::SetupStepDescFrame => "Gövde sınıfı ve motor yerleşimini belirleyin",
        Key::SetupStepDescAccel => "6 eksenli ivmeölçer oryantasyon kalibrasyonu",
        Key::SetupStepDescLevel => "Yatay ufuk, jiroskop ve barometre sıfırlaması",
        Key::SetupStepDescCompass => "Dahili ve harici pusula manyetik kalibrasyonu",
        Key::SetupStepDescRc => "Kumanda kanalları, sınır değerler ve yön ayarları",
        Key::SetupStepDescFlightModes => "Kanal 5/mod anahtarı uçuş modu atamaları",
        Key::SetupStepDescBattery => "Batarya monitörü, kapasite ve voltaj çarpanı",
        Key::SetupStepDescServoOutputs => "SERVO1-16 atamaları, PWM limitleri, test ve röleler",
        Key::SetupStepDescFailsafe => "Sinyal ve güç kaybı güvenlik eylemleri",
        Key::SetupStepDescMotorTest => "Motor yönlerini ve dönüş sırasını güvenle test edin",
        Key::SetupStepDescEsc => "Elektronik hız kontrolcüsü (ESC) gaz aralığı kalibrasyonu",
        Key::SetupFlashDetecting => "Kart algılanıyor...",
        Key::SetupFlashErasing => "Flaş siliniyor...",
        Key::SetupFlashProgramming => "Yazılıyor...",
        Key::SetupFlashVerifying => "Doğrulanıyor...",
        Key::SetupFlashRebooting => "Yeniden başlatılıyor...",
        Key::SetupFlashDone => "Firmware yüklendi",
        Key::SetupFlashFailed => "Firmware yüklenemedi",
        Key::SetupDisconnectedNotice => {
            "Araç bağlı değil — ayarları görüntülemek ve kalibrasyon yapmak için araca bağlanın."
        }
        Key::SetupSidebarTitle => "Kurulum adımları",
        Key::SetupStatusCompleted => "Tamamlandı",
        Key::SetupStatusWaitingHardware => "Donanım bekliyor",
        Key::SetupStatusPending => "Bekliyor",
        Key::SetupNavBack => "Geri",
        Key::SetupNavNext => "İleri",
        Key::SetupPropellerBanner => {
            "Dikkat: Pervaneleri mutlaka sökün! Bu işlem sırasında motorlar aniden dönebilir."
        }
        Key::SetupCustom => "Özel",
        Key::SetupUnknownMode => "Bilinmeyen",
        Key::SetupSecondsUnit => "sn",
        Key::SetupFwExperimentalNotice => {
            "Gerçek kartta doğrulandı: Cube Orange+ (ArduCopter 4.7.3). Diğer kartlar henüz denenmedi."
        }
        Key::SetupFwInstr1 => "Pervaneleri sökün ve bataryayı çıkarın.",
        Key::SetupFwInstr2 => "Otopilot kartını USB kablosuyla bilgisayara bağlayın.",
        Key::SetupFwInstr3 => "Kart algılandığında sürümü veya özel .apj dosyasını seçin.",
        Key::SetupFwInstr4 => "Firmware yükle butonuna basın ve işlem bitene kadar bekleyin.",
        Key::SetupFwDetectedBoard => "Algılanan otopilot kartı",
        Key::SetupFwCurrentLink => "Mevcut bağlantı",
        Key::SetupFwNoBoard => "Bağlı kart algılanamadı. USB kablosunu kontrol edin.",
        Key::SetupFwRefresh => "Yenile",
        Key::SetupFwReleaseTitle => "Yüklenecek sürüm",
        Key::SetupFwOptOfficial => "Resmi sürüm (Official)",
        Key::SetupFwOptBeta => "Beta sürüm",
        Key::SetupFwOptDev => "Geliştirici (Dev)",
        Key::SetupFwOptCustom => "Özel .apj dosyası",
        Key::SetupFwFilePath => "Dosya yolu:",
        Key::SetupFwFileHint => "C:\\yol\\arducopter.apj",
        Key::SetupFwUsbOnlyWarn => {
            "Telemetri veya kablosuz bağlantı üzerinden firmware yüklenemez. Kartı USB kablo ile bağlayın."
        }
        Key::SetupFwFlashBtn => "Firmware yükle",
        Key::SetupFwFlashConfirmDesc => {
            "Otopilota yeni firmware yazılacak. Kart bootloader moduna geçecek ve mevcut bağlantı kesilecektir."
        }
        Key::SetupFwErrNoBoard => "Kart algılanmadı, firmware yüklenmedi",
        Key::SetupFrameInstr1 => "Aracınızın kol sayısına göre çerçeve sınıfını seçin.",
        Key::SetupFrameInstr2 => {
            "Kol yerleşimine uygun çerçeve tipini (X, Plus, V veya H) belirleyin."
        }
        Key::SetupFrameInstr3 => {
            "Şemadaki motor numaralarını ve dönüş yönlerini doğrulayıp kaydedin."
        }
        Key::SetupFrameClassLabel => "Çerçeve sınıfı (FRAME_CLASS)",
        Key::SetupFrameTypeLabel => "Çerçeve tipi (FRAME_TYPE)",
        Key::SetupFrameQuad => "Quad (4 motor)",
        Key::SetupFrameHexa => "Hexa (6 motor)",
        Key::SetupFrameOcta => "Octa (8 motor)",
        Key::SetupFrameOctaQuad => "OctaQuad (8 motor koaksiyel)",
        Key::SetupFrameY6 => "Y6 (6 motor Y-tipi)",
        Key::SetupFrameSaveBtn => "Çerçeve parametrelerini kaydet",
        Key::SetupFrameSavedFeedback => "Parametreler otopilota gönderildi.",
        Key::SetupAccelInstr1 => "İvmeölçer kalibrasyonunu başlat butonuna basın.",
        Key::SetupAccelInstr2 => {
            "Aracı şemada turuncuyla gösterilen pozisyona getirip sabit tutun."
        }
        Key::SetupAccelInstr3 => "Her pozisyon için Pozisyonu onayla butonuna basın.",
        Key::SetupAccelInstr4 => "Altı pozisyon tamamlandığında sonuç mesajını kontrol edin.",
        Key::SetupAccelStartBtn => "İvmeölçer kalibrasyonunu başlat",
        Key::SetupLevelInstr1 => "Aracı tamamen düz ve titreşimsiz bir zemine yerleştirin.",
        Key::SetupLevelInstr2 => "Seviye kalibrasyonuyla yatay ufku sıfırlayın.",
        Key::SetupLevelInstr3 => "Gerekirse jiroskop ve barometre kalibrasyonunu da çalıştırın.",
        Key::SetupLevelTitle => "Yapay ufuk / seviye",
        Key::SetupLevelDesc => "Aracı düz ve hareketsiz zemine koyun.",
        Key::SetupLevelBtn => "Seviyeyi kalibre et",
        Key::SetupGyroTitle => "Jiroskop (Gyro)",
        Key::SetupGyroDesc => "Aracı hareketsiz tutarak sıfır ofsetlerini alır.",
        Key::SetupGyroBtn => "Jiroskop kalibre et",
        Key::SetupBaroTitle => "Barometre",
        Key::SetupBaroDesc => "Hava akımı olmayan ortamda zemin irtifasını sıfırlar.",
        Key::SetupBaroBtn => "Barometre kalibre et",
        Key::SetupCompassInstr1 => "Metal nesnelerden ve güç kablolarından uzak bir alana geçin.",
        Key::SetupCompassInstr2 => "Pusula kalibrasyonunu başlat butonuna basın.",
        Key::SetupCompassInstr3 => "Aracı tüm eksenlerde (yaw, pitch, roll) yavaşça döndürün.",
        Key::SetupCompassInstr4 => {
            "İlerleme tamamlandığında kalibrasyonu kabul edip otopilotu yeniden başlatın."
        }
        Key::SetupCompassProgressTitle => "Kalibrasyon ilerlemesi",
        Key::SetupCompassRebootDesc => {
            "Yeni pusula ofsetlerinin etkinleşmesi için otopilotu yeniden başlatın."
        }
        Key::SetupCompassRebootBtn => "Otopilotu yeniden başlat",
        Key::SetupCompassStartBtn => "Pusula kalibrasyonunu başlat",
        Key::SetupCompassRunningMsg => "Pusula kalibrasyonu devam ediyor... Aracı döndürün.",
        Key::SetupCompassAcceptBtn => "Kalibrasyonu kabul et",
        Key::SetupCompassAcceptTitle => "Pusula kalibrasyonunu kabul et",
        Key::SetupCompassAcceptDesc => {
            "Yeni pusula ofsetleri kaydedilecek. Değişikliklerin geçerli olması için otopilotun yeniden başlatılması gerekecektir."
        }
        Key::SetupCompassSuccessMsg => "Pusula kalibrasyonu başarıyla tamamlandı.",
        Key::SetupCompassMotTitle => "Pusula-motor etkileşimi (CompassMot)",
        Key::SetupCompassMotDesc => {
            "Motor akımının pusula manyetik alanına etkisini ölçer; otopilot COMPASS_MOT_X/Y/Z ve COMPASS_MOTCT parametrelerini kaydeder."
        }
        Key::SetupCompassMotChkSecured => "Araç sağlam bağlandı",
        Key::SetupCompassMotChkProps => "Pervaneler takılı, etrafta kimse yok",
        Key::SetupCompassMotChkRc => "Kumanda bağlı, gaz en altta",
        Key::SetupCompassMotStartBtn => "CompassMot başlat",
        Key::SetupCompassMotConfirmTitle => "CompassMot kalibrasyonunu başlat",
        Key::SetupCompassMotConfirmDesc => {
            "Pervaneler takılıyken araç motorları %50-75 gaz aralığına kadar çalışacaktır. Aracın yere sağlam bağlandığından ve kumanda gaz çubuğunun en altta olduğundan emin olun."
        }
        Key::SetupCompassMotStartingMsg => "CompassMot komutu araca gönderiliyor, onay bekleniyor…",
        Key::SetupCompassMotRunInstr => {
            "Gazı kumandadan %50–75'e çıkarın, 5–10 sn tutun, gazı sıfıra indirin, sonra «Bitir ve kaydet»e basın. Motorlar bu butona basılana kadar arm'lı kalır."
        }
        Key::SetupCompassMotWaitingData => "Araçtan COMPASSMOT_STATUS verisi bekleniyor…",
        Key::SetupCompassMotStaleWarn => "3 saniyedir araçtan CompassMot mesajı alınamadı",
        Key::SetupCompassMotThrottleLabel => "Gaz",
        Key::SetupCompassMotCurrentLabel => "Akım",
        Key::SetupCompassMotInterferenceLabel => "Etkileşim",
        Key::SetupCompassMotCompLabel => "Kompanzasyon vektörü",
        Key::SetupCompassMotStopBtn => "Bitir ve kaydet",
        Key::SetupCompassMotFinishSending => "Bitirme komutu gönderiliyor…",
        Key::SetupCompassMotFinishFailed => {
            "Bitirme komutu gönderilemedi. Motorlar dönüyorsa aracın gücünü kesin:"
        }
        Key::SetupCompassMotStopHint => {
            "Bitirme komutu gönderildi; araç motorları durdurup sonucu kaydediyor…"
        }
        Key::SetupCompassMotReadingParams => {
            "Araçtan COMPASS_MOT_* ve COMPASS_MOTCT parametreleri okunuyor…"
        }
        Key::SetupCompassMotResultTitle => "CompassMot sonucu",
        Key::SetupCompassMotCancelledMsg => "Kalibrasyon iptal edildi veya başarısız oldu.",
        Key::SetupCompassMotNoParamsMsg => "Araçtan COMPASS_MOT_* parametreleri okunamadı.",
        Key::SetupCompassMotSavedParamsTitle => "Araçtan okunan parametreler",
        Key::SetupCompassMotVehicleMsgsTitle => "Araç mesajları (STATUSTEXT)",
        Key::SetupCompassMotDisconnectedErr => {
            "Bağlantı kesildi — CompassMot ilerlemesi doğrulanamıyor."
        }
        Key::SetupCompassMotArmedByOther => {
            "Araç başka bir kaynak tarafından ARM edildi (CompassMot verisi yok)."
        }
        Key::SetupCompassMotResetBtn => "Sıfırla",
        Key::SetupCompassMotRefreshParamsBtn => "Parametreleri tekrar oku",
        Key::SetupCompassMotCheckAllHint => {
            "Başlatmak için tüm güvenlik kontrollerini işaretleyin."
        }
        Key::SetupCompassMotTierGood => "İyi (< %30)",
        Key::SetupCompassMotTierWarn => "Orta (%30–60)",
        Key::SetupCompassMotTierHigh => "Yüksek (> %60)",
        Key::SetupRcInstr1 => "Vericiyi açın ve alıcının otopilota bağlı olduğundan emin olun.",
        Key::SetupRcInstr2 => {
            "Çubuk kalibrasyonu başlatıp tüm çubukları ve anahtarları uçlara sürün."
        }
        Key::SetupRcInstr3 => {
            "Çubukları ortaya (gazı en alta) getirip trim ve kalibrasyonu tamamlayın."
        }
        Key::SetupRcInstr4 => "Gerekirse ters kanalları işaretleyip parametreleri kaydedin.",
        Key::SetupRcCh3Throttle => "CH3 (Gaz)",
        Key::SetupRcReversed => "Ters",
        Key::SetupRcStartCalBtn => "Çubuk kalibrasyonu başlat",
        Key::SetupRcSaveTrimBtn => "Trim noktalarını kaydet",
        Key::SetupRcFinishCalBtn => "Kalibrasyonu tamamla",
        Key::SetupRcMapTitle => "RCMAP çubuk kanal eşlemeleri",
        Key::SetupRcSaveBtn => "Kumanda parametrelerini kaydet",
        Key::SetupRcSaveConfirmDesc => {
            "RCMAP, yön terslemeleri ve çubuk limitleri otopilota yazılacak. Kontrol yönlerini mutlaka fiziki olarak kontrol edin."
        }
        Key::SetupFmInstr1 => "Kumandadaki uçuş modu anahtarının bağlı olduğu kanalı seçin.",
        Key::SetupFmInstr2 => {
            "Anahtarı konumlar arasında geçirerek şemada aktif yuvayı kontrol edin."
        }
        Key::SetupFmInstr3 => "Her yuva için istediğiniz uçuş modunu seçip kaydedin.",
        Key::SetupFmChannelLabel => "Uçuş modu kanalı (FLTMODE_CH):",
        Key::SetupFmSlotActive => "Aktif",
        Key::SetupFmSaveBtn => "Uçuş modlarını kaydet",
        Key::SetupFmSavedFeedback => "Uçuş modları kaydedildi.",
        Key::SetupBattInstr1 => {
            "Güç modülünü batarya ile otopilot arasına bağlayıp izleme tipini seçin."
        }
        Key::SetupBattInstr2 => "Kullandığınız pilin nominal kapasitesini (mAh) girin.",
        Key::SetupBattInstr3 => "Gerçek voltajı multimetreyle ölçüp voltaj çarpanını hesaplayın.",
        Key::SetupBattInstr4 => "Batarya parametrelerini otopilota kaydedin.",
        Key::SetupBattMonitorLabel => "İzleme tipi (BATT_MONITOR):",
        Key::SetupBattDisabled => "Devre dışı (0)",
        Key::SetupBattVoltOnly => "Sadece gerilim (3)",
        Key::SetupBattVoltCurr => "Gerilim ve akım (4)",
        Key::SetupBattCapacityLabel => "Kapasite (BATT_CAPACITY mAh):",
        Key::SetupBattVoltMultLabel => "Gerilim çarpanı (BATT_VOLT_MULT):",
        Key::SetupBattAmpPerVltLabel => "Akım çarpanı (BATT_AMP_PERVLT):",
        Key::SetupBattMeasuredLabel => "Voltmetre ile ölçülen gerilim:",
        Key::SetupBattMeasuredHint => "Örn. 12.58",
        Key::SetupBattCalcBtn => "Çarpanı hesapla",
        Key::SetupBattSaveBtn => "Batarya parametrelerini kaydet",
        Key::SetupBattSavedFeedback => "Batarya parametreleri kaydedildi.",
        Key::SetupFsActionRtlLand => "RTL / İniş",
        Key::SetupFsInstr1 => {
            "Kumanda veya yer istasyonu bağlantısı kesildiğinde uygulanacak failsafe'i açın."
        }
        Key::SetupFsInstr2 => "Düşük ve kritik batarya gerilim eşiklerini pilinize göre ayarlayın.",
        Key::SetupFsInstr3 => {
            "Gerekirse coğrafi çit ile maksimum irtifa sınırını belirleyip kaydedin."
        }
        Key::SetupFsThrEnableLabel => "Gaz failsafe (FS_THR_ENABLE):",
        Key::SetupFsEnabledRtl => "Etkin (RTL)",
        Key::SetupFsEnabled1 => "Etkin (1)",
        Key::SetupFsThrValLabel => "Gaz eşik PWM (FS_THR_VALUE):",
        Key::SetupFsGcsEnableLabel => "GCS failsafe (FS_GCS_ENABLE):",
        Key::SetupFsLowVoltLabel => "Düşük batarya gerilimi (V):",
        Key::SetupFsCritVoltLabel => "Kritik batarya gerilimi (V):",
        Key::SetupFsFenceEnableLabel => "Coğrafi çit (FENCE_ENABLE):",
        Key::SetupFsMaxAltLabel => "Maksimum irtifa (m):",
        Key::SetupFsSaveBtn => "Failsafe parametrelerini kaydet",
        Key::SetupFsSavedFeedback => "Failsafe parametreleri kaydedildi.",
        Key::SetupMotorInstr1 => "Test öncesinde tüm pervaneleri mutlaka sökün.",
        Key::SetupMotorInstr2 => "Araç disarm durumundayken test etmek istediğiniz motoru seçin.",
        Key::SetupMotorInstr3 => "Düşük bir gaz yüzdesi ve kısa bir süre belirleyin.",
        Key::SetupMotorInstr4 => "Testi başlatıp motor sırasının şemayla eşleştiğini doğrulayın.",
        Key::SetupMotorArmedErr => {
            "Araç ARM durumunda. Motor testi yapabilmek için önce disarm edin."
        }
        Key::SetupMotorSelectLabel => "Test edilecek motor",
        Key::SetupMotorFrameDetected => "Araçtan okunan çerçeve",
        Key::SetupMotorFrameWaiting => {
            "Çerçeve bilgisi (FRAME_CLASS / FRAME_TYPE) araçtan bekleniyor. Gelene kadar motor testi kapalı."
        }
        Key::SetupMotorFrameUnsupported => {
            "Bu çerçeve türü için motor şeması yok. Yanlış motoru döndürmemek için motor testi kapalı."
        }
        Key::SetupMotorTestOrderHint => "ArduPilot test sırası (burundan saat yönünde)",
        Key::SetupIllNoDiagram => "Bu çerçeve için şema yok",
        Key::SetupMotorThrottleLabel => "Gaz yüzdesi (Maks %20):",
        Key::SetupMotorDurationLabel => "Süre (Maks 5 sn):",
        Key::SetupServoArmedWarning => {
            "Araç ARM durumunda. Servo parametre yazma, servo testi ve röle değiştirme kapalı; önce disarm edin."
        }
        Key::SetupServoMotorConfirmTitle => "Motor çıkış değişikliğini onayla",
        Key::SetupServoMotorConfirmDesc => {
            "Bu işlem motor işlevine bağlı çıkışları değiştiriyor. Yanlış atama motorların başka sırayla dönmesine yol açar. Pervaneleri sökmeden devam etmeyin."
        }
        Key::SetupServoNoParams => {
            "Araçtan SERVO1..16 parametreleri alınamadı. Parametre senkronizasyonunu bekleyin veya yenileyin."
        }
        Key::SetupServoPullingParams => "Eksik servo parametreleri araçtan okunuyor...",
        Key::SetupServoColOutput => "Çıkış",
        Key::SetupServoColPwm => "Canlı PWM",
        Key::SetupServoColFunction => "İşlev",
        Key::SetupServoColMin => "Min",
        Key::SetupServoColTrim => "Trim",
        Key::SetupServoColMax => "Maks",
        Key::SetupServoColRev => "Ters",
        Key::SetupServoColTest => "Test",
        Key::SetupServoColStatus => "Durum",
        Key::SetupServoMotorLockedTooltip => {
            "Motor işlevi için çıkış testi kapalıdır; bunun yerine Motor Testi adımını kullanın."
        }
        Key::SetupServoTestBtn => "Test",
        Key::SetupServoTestSend => "Gönder",
        Key::SetupServoTestClose => "Kapat",
        Key::SetupServoTestPwmLabel => "Test PWM:",
        Key::SetupServoSaveBtn => "Kaydet",
        Key::SetupServoSavingBtn => "Kaydediliyor...",
        Key::SetupServoRevertBtn => "Geri al",
        Key::SetupServoUnsavedNotice => "Kaydedilmemiş servo değişiklikleri var.",
        Key::SetupServoSaveSuccess => "Tüm servo değişiklikleri araçtan doğrulandı.",
        Key::SetupServoSaveFailed => "Bazı servo parametreleri yazılamadı veya doğrulanamadı.",
        Key::SetupServoValidationOrder => {
            "Min < Trim < Max olmalı ve değerler 800-2200 aralığında kalmalı."
        }
        Key::SetupServoRelaysTitle => "Röle çıkışları (RELAY1..6)",
        Key::SetupServoRelaysEmpty => "Araçta tanımlı RELAY parametresi bulunamadı.",
        Key::SetupServoRelayOn => "Aç",
        Key::SetupServoRelayOff => "Kapat",
        Key::SetupServoRelayPinPrefix => "Pin:",
        Key::SetupServoPwmStreamHint => "Canlı PWM (5 Hz SERVO_OUTPUT_RAW)",
        Key::SetupEscInstr1 => "Pervaneleri mutlaka sökün ve bataryayı çıkarın.",
        Key::SetupEscInstr2 => "ESC kalibrasyonunu başlat butonuna basın (ESC_CALIBRATION=3).",
        Key::SetupEscInstr3 => "USB kablosunu çıkarın ve bataryayı takın.",
        Key::SetupEscInstr4 => {
            "LED'ler kırmızı-mavi yanıp söndüğünde bataryayı çıkarıp tekrar takın."
        }
        Key::SetupEscInstr5 => "Gaz çubuğunu en aşağı çekip onay bip seslerini dinleyin.",
        Key::SetupEscExperimentalNotice => "ESC kalibrasyonu gerçek kartta henüz denenmedi.",
        Key::SetupEscArmedErr => "Araç ARM durumunda. İşlem için önce disarm edin.",
        Key::SetupEscStartBtn => "ESC kalibrasyonunu başlat",
        Key::SetupEscConfirmTitle => "ESC kalibrasyonu",
        Key::SetupEscConfirmDesc => {
            "ESC_CALIBRATION parametresi 3 olarak ayarlanacak ve sonraki açılışta motorlar maksimum gaz sinyali alabilir."
        }
        Key::SetupIllFront => "Ön",
        Key::SetupIllPoseLevelTitle => "Düz",
        Key::SetupIllPoseLevelHint => "Düz zemine koyun",
        Key::SetupIllPoseLeftTitle => "Sol yan",
        Key::SetupIllPoseLeftHint => "90° sola yatırın",
        Key::SetupIllPoseRightTitle => "Sağ yan",
        Key::SetupIllPoseRightHint => "90° sağa yatırın",
        Key::SetupIllPoseNoseDownTitle => "Burun aşağı",
        Key::SetupIllPoseNoseDownHint => "Burnu yere dik tutun",
        Key::SetupIllPoseNoseUpTitle => "Burun yukarı",
        Key::SetupIllPoseNoseUpHint => "Burnu göğe dik tutun",
        Key::SetupIllPoseBackTitle => "Sırtüstü",
        Key::SetupIllPoseBackHint => "Ters çevirip koyun",
        Key::SetupIllPoseFallbackTitle => "Pozisyon",
        Key::SetupIllCalibDone => "Kalibrasyon tamamlandı",
        Key::SetupIllThrottleYaw => "Gaz / Yaw",
        Key::SetupIllLevel => "Seviye",
        Key::SetupIllPowerModule => "Güç modülü",
        Key::SetupIllFsRcLoss => "RC kaybı",
        Key::SetupIllFsGcsLoss => "GCS kaybı",
        Key::SetupIllFsGeofence => "Coğrafi çit",
        Key::SetupIllFsOff => "kapalı",
        Key::SetupIllFsActionLand => "İniş",
        Key::SetupIllBattPack => "LiPo pil",
        Key::SetupIllRoll => "Roll",
        Key::SetupIllPitch => "Pitch",
        Key::SetupIllBootloaderConnected => "Bootloader bağlı",
        Key::SetupIllUsbReady => "USB bağlantısı hazır",
        Key::SetupIllConnectUsb => "USB kablosunu bağlayın",
        Key::SetupIllWaitingSwitch => "Anahtar konumu bekleniyor",
        Key::SetupIllEscHigh => "Tam gaz",
        Key::SetupIllEscLow => "Alt",
        Key::SetupIllEscStageMax => "Tam gaz",
        Key::SetupIllEscStagePower => "Güç / Bip",
        Key::SetupIllEscStageMin => "Alt gaz",
        Key::SetupIllNoProps => "Pervanesiz",
        Key::SplashSettingsLoaded => "Ayarlar yüklendi",
        Key::SplashPreparingMap => "Harita hazırlanıyor",
        Key::SplashConnectingVehicle => "Araç bağlantısı başlatılıyor",
        Key::SplashReady => "Hazır",

        // Joystick
        Key::JoystickSubtitle => {
            "Oyun kumandası / joystick cihazları, eksen eşleme ve MANUAL_CONTROL çıkışı"
        }
        Key::JoystickNotSupported => "Joystick desteklenmiyor",
        Key::JoystickControlTitle => "Joystick kontrolü",
        Key::JoystickControlDesc => {
            "Etkinleştirildiğinde bağlı araca 20 Hz hızında MANUAL_CONTROL komutu gönderir (oturumluk, varsayılan kapalı)"
        }
        Key::JoystickControlActive => "Aktif · 20 Hz",
        Key::JoystickEnableTooltip => "Joystick kontrolünü aç",
        Key::JoystickDisableTooltip => "Joystick kontrolünü kapat",
        Key::JoystickActiveBadgeTooltip => "Joystick ile MANUAL_CONTROL gönderiliyor (20 Hz)",
        Key::JoystickDevicesGroup => "Cihazlar",
        Key::JoystickNoDevices => "Bağlı joystick veya oyun kumandası bulunamadı.",
        Key::JoystickDeviceConnected => "Bağlı",
        Key::JoystickDeviceDisconnected => "Bağlı değil",
        Key::JoystickMappingGroup => "Eksen eşleme",
        Key::JoystickSelectDeviceHint => {
            "Eksen eşlemesini düzenlemek için yukarıdan bir cihaz seçin."
        }
        Key::JoystickApplyMode2 => "Mod 2 varsayılanları",
        Key::JoystickClearMapping => "Eşlemeyi temizle",
        Key::JoystickAxisNotMapped => "Seçilmedi",
        Key::JoystickRoll => "Roll (Yatış)",
        Key::JoystickPitch => "Pitch (Yunuslama)",
        Key::JoystickThrottle => "Throttle (Gaz)",
        Key::JoystickYaw => "Yaw (Sapma)",
        Key::JoystickInvertLabel => "Ters",
        Key::JoystickDeadbandLabel => "Ölü bölge",
        Key::JoystickLiveMonitorGroup => "Canlı eksenler ve butonlar",
        Key::JoystickLiveAxesLabel => "Eksen değerleri",
        Key::JoystickLiveButtonsLabel => "Buton durumları",
        Key::JoystickButtonsReadOnlyNote => {
            "Not: Butonlar yalnızca izleme içindir; arm, mod değişimi veya komut tetiklemez."
        }
        Key::JoystickGateNoDevice => "Eşlenmiş bir joystick cihazı bağlı değil",
        Key::JoystickGateNotMapped => "Cihaz için gaz (Throttle) ekseni eşlenmemiş",
        Key::JoystickGateThrottleNotCentered => "Gaz çubuğu merkezde değil (|gaz| < 0.1 olmalı)",
        Key::JoystickToastEnabled => "Joystick kontrolü açıldı",
        Key::JoystickToastDisabled => "Joystick kontrolü kapatıldı",
        Key::JoystickToastDeviceDisconnected => "Joystick bağlantısı kesildi — kontrol durduruldu",
        Key::JoystickToastLinkLost => "Araç bağlantısı koptu — joystick kontrolü durduruldu",
        Key::JoystickToastVehicleDisconnected => {
            "Araç bağlantısı kesildi — joystick kontrolü durduruldu"
        }
        Key::JoystickToastVehicleChanged => "Araç değişti — joystick kontrolü durduruldu",
        Key::JoystickToastAxesStale => "Joystick veri akışı durdu — kontrol durduruldu",
        Key::JoystickToastSendFailed => "Joystick komutu gönderilemedi — kontrol durduruldu",
        // Parameters pull method
        Key::ParamsDownloadedViaMavlink => "MAVLink ile indirildi",
        // Analysis - Files (MAVFTP)
        Key::FilesPathLabel => "Yol",
        Key::FilesUpBtn => "Üst",
        Key::FilesRefreshBtn => "Yenile",
        Key::FilesGoBtn => "Git",
        Key::FilesUploadBtn => "Yükle",
        Key::FilesNewFolderBtn => "Yeni klasör",
        Key::FilesLuaShortcutBtn => "Lua scriptleri",
        Key::FilesUploadScriptBtn => "Script yükle",
        Key::FilesColName => "Ad",
        Key::FilesColType => "Tür",
        Key::FilesColSize => "Boyut",
        Key::FilesColActions => "İşlemler",
        Key::FilesTypeDir => "Klasör",
        Key::FilesTypeFile => "Dosya",
        Key::FilesDownloadBtn => "İndir",
        Key::FilesDeleteBtn => "Sil",
        Key::FilesCancelBtn => "İptal",
        Key::FilesDisconnected => "Araç bağlı değil. Dosyaları görmek için bir araca bağlanın.",
        Key::FilesLoading => "Klasör listeleniyor…",
        Key::FilesEmptyFolder => "Bu klasör boş.",
        Key::FilesArmedWriteDisabled => "Araç arm durumundayken yazma ve silme kilitlidir.",
        Key::FilesNoWritePerm => "Dosya yazma veya silme yetkiniz yok.",
        Key::FilesNewFolderTitle => "Yeni klasör oluştur",
        Key::FilesNewFolderLabel => "Klasör adı:",
        Key::FilesNewFolderPlaceholder => "ör. scripts",
        Key::FilesNewFolderConfirm => "Oluştur",
        Key::FilesDeleteConfirmTitle => "Silmeyi onayla",
        Key::FilesDeleteConfirmBtn => "Kalıcı olarak sil",
        Key::FilesScriptsMissingTitle => "Lua script klasörü bulunamadı",
        Key::FilesScriptsMissingDesc => "Araçta /APM/scripts klasörü henüz yok. Oluşturulsun mu?",
        Key::FilesScriptsCreateBtn => "Klasör oluştur",
        Key::FilesScriptConfirmTitle => "Lua script yüklemesini onayla",
        Key::FilesScriptConfirmWarning => {
            "Bu script yeniden başlatma sonrasında uçuş kontrolcüsünde çalışacak ve araç davranışını değiştirebilir."
        }
        Key::FilesScriptScrEnableNote => {
            "Lua scriptlerin çalışması için araçta SCR_ENABLE=1 olmalıdır (bu işlem parametreyi otomatik değiştirmez)."
        }
        Key::FilesScriptUploadConfirmBtn => "Scripti yükle",
        Key::FilesCrcVerified => "CRC32 doğrulandı",
        Key::FilesCrcMismatch => "CRC32 doğrulaması uyuşmadı",
        Key::FilesCrcUnavailable => "Yüklendi (CRC32 doğrulanamadı)",
        // Updates
        Key::SettingsGroupUpdates => "Güncellemeler",
        Key::SettingsUpdateCheckLabel => "Güncellemeleri denetle",
        Key::SettingsUpdateCheckDesc => {
            "Başlangıçta yeni sürümleri günde en fazla bir kez denetler"
        }
        Key::SettingsUpdatePrereleaseLabel => "Ön sürümleri dahil et",
        Key::SettingsUpdatePrereleaseDesc => {
            "Alfa ve beta sürümlerini güncelleme denetimine dahil eder"
        }
        Key::SettingsUpdateNowLabel => "Sürüm denetimi",
        Key::SettingsUpdateCheckNowBtn => "Şimdi denetle",
        Key::SettingsUpdateChecking => "Denetleniyor…",
        Key::SettingsUpdateViewBtn => "Ayrıntılar",
        Key::UpdateOpenReleasePage => "Sürüm sayfasını aç",
        Key::UpdateSkipVersion => "Bu sürümü atla",
        Key::UpdateNoNotes => "Bu sürüm için sürüm notu eklenmemiş.",
        Key::UpdateQueuedArmedToast => {
            "Araç arm durumundayken güncelleme penceresi açılmaz — disarm sonrası açılacak"
        }
        // Multi-vehicle
        Key::MultiVehicleHeader => "Araçlar",
        Key::MultiVehicleChipTooltip => "Aktif aracı değiştir",

        // MAVLink sharing
        Key::ShareSubtitle => {
            "Araç bağlantısını yerel ağdaki diğer istasyonlarla UDP üzerinden paylaşın"
        }
        Key::ShareGroupConfig => "Paylaşım ayarları",
        Key::ShareEnableLabel => "Ağ paylaşımını aç",
        Key::ShareEnableDesc => "Araç bağlıyken UDP üzerinden MAVLink trafiğini paylaşır",
        Key::SharePortLabel => "UDP portu",
        Key::SharePortDesc => "Varsayılan 14551 (oturumun kendi UDP portuyla aynı olamaz)",
        Key::ShareGcsSysidLabel => "Bu istasyonun GCS kimliği",
        Key::ShareGcsSysidDesc => {
            "Ana istasyon 255. Başka bir PC'nin paylaşımına bağlanan istasyon 254 kullanmalı. Yeniden bağlanınca geçerli olur."
        }
        Key::SharePortInvalid => "Port 1 ile 65535 arasında geçerli bir sayı olmalı",
        Key::ShareModeLabel => "Erişim modu",
        Key::ShareModeDesc => "Salt okunur mod yalnızca telemetri ve okuma isteklerine izin verir",
        Key::ShareModeReadOnly => "Salt okunur",
        Key::ShareModeFullControl => "Tam kontrol",
        Key::ShareModeArmedTooltip => "Tam kontrol modu yalnızca araç disarm iken açılabilir",
        Key::ShareModeNoPermTooltip => "Bu işlem için Uçuş Kontrolü yetkisi gerekir",
        Key::ShareFullControlConfirmTitle => "Tam kontrol modu açılsın mı?",
        Key::ShareFullControlConfirmDesc => {
            "Dikkat: Tam kontrol modunda ağdaki diğer cihazlar aracı arm edebilir, uçuş modunu değiştirebilir ve uçurabilir."
        }
        Key::ShareReadOnlySysidNotice => {
            "Salt okunur modda diğer istasyona farklı bir GCS sistem kimliği verin (ör. 254). Kendi sistem kimliğimizle (255) gelen paketler çakışmayı önlemek için düşürülür."
        }
        Key::ShareSigningNotice => {
            "Bu bağlantı MAVLink2 imzalama kullanıyor. Komutların kabul edilmesi için diğer cihazların da kendi imzalama anahtarına sahip olması gerekir; paketler yeniden imzalanmaz."
        }
        Key::ShareWaitingConnectNotice => {
            "Paylaşım açık — bir araca bağlanıldığında UDP sunucusu otomatik başlatılır."
        }
        Key::ShareGroupAddresses => "Yerel ağ adresleri ve yardım",
        Key::ShareLanIpsLabel => "Bu bilgisayarın IPv4 adresleri",
        Key::ShareNoLanIp => "Yerel ağ IPv4 adresi bulunamadı",
        Key::ShareHelpText => {
            "Telefonda QGroundControl: Bağlantı ekle > UDP > sunucu <ip>:<port>. Başka Lunar GCS: udpout:<ip>:<port>"
        }
        Key::ShareGroupTargets => "Ek hedefler (ip:port)",
        Key::ShareTargetHint => "ör. 192.168.1.50:14550",
        Key::ShareTargetAddBtn => "Ekle",
        Key::ShareTargetRemoveBtn => "Kaldır",
        Key::ShareTargetEmpty => {
            "Henüz sabit hedef eklenmedi. Konuşmadan önce paket göndermek istediğiniz adresleri ekleyebilirsiniz."
        }
        Key::ShareGroupClients => "Bağlı istemciler",
        Key::ShareClientsColAddr => "Adres",
        Key::ShareClientsColSysid => "SysID",
        Key::ShareClientsColInOut => "Gelen / Giden",
        Key::ShareClientsColDropped => "Düşürülen",
        Key::ShareClientsColLastSeen => "Son görülme",
        Key::ShareClientsColAction => "İşlem",
        Key::ShareKickBtn => "Çıkar",
        Key::ShareClientsEmpty => "Henüz bağlı istemci yok.",
        Key::ShareClientsDisabled => "Paylaşım kapalı.",

        // Weather & Airspace
        Key::NavWeather => "Hava",
        Key::NavWeatherHint => "Uçuş havası, uzay havası ve hava sahası",
        Key::WxTitle => "Uçuş havası ve hava sahası",
        Key::WxSubtitle => {
            "Bağlı aracın konumuna göre meteoroloji, Kp, GNSS uydu ve hava sahası özeti"
        }
        Key::WxOptInTitle => "Uçuş havası ve hava sahası kapalı",
        Key::WxOptInDesc => {
            "Açıldığında Open-Meteo (yedek MET Norway), NOAA SWPC, CelesTrak ve openAIP kaynaklarından veri alır. Hava durumu servisine yalnızca aracın 0.01 dereceye (~1 km) yuvarlanmış konumu gönderilir; araca hiçbir komut gönderilmez."
        }
        Key::WxOptInBtn => "Aç",
        Key::WxDisabledNotice => {
            "Ayarlardan kapalı. Hava sayfasından veya Ayarlar bölümünden açılabilir."
        }
        Key::WxWaitingVehicleFix => "Araç bağlanıp konum alınca gösterilir",
        Key::WxNoInternet => "İnternet bağlantısı yok",
        Key::WxNoInternetHint => {
            "İstek başarısız oldu veya zaman aşımına uğradı; her 60 sn otomatik yeniden denenir."
        }
        Key::WxRefreshBtn => "Yenile",
        Key::WxRefreshing => "Yenileniyor…",
        Key::WxAdvisoryNotice => {
            "Öneridir, resmî değildir. Uçmadan önce bulunduğun ülkenin havacılık otoritesini ve NOTAM'ları kontrol et."
        }
        Key::WxShgmLinkBtn => "SHGM İHA (iha.shgm.gov.tr)",
        Key::WxVerdictGo => "Uçuşa uygun",
        Key::WxVerdictCaution => "Dikkatli",
        Key::WxVerdictNoGo => "Uçuşa uygun değil",
        Key::WxVerdictUnknown => "Belirsiz",
        Key::WxPresetLabel => "Limit profili",
        Key::WxPresetTeknofest => "TEKNOFEST",
        Key::WxPresetSmallQuad => "Küçük quad",
        Key::WxPresetCustom => "Özel",
        Key::WxFlightAltLabel => "Uçuş irtifası",
        Key::WxAllLimitsOk => "Değerlendirilen tüm ölçütler belirlenen sınırlar içinde.",
        Key::WxNowTitle => "Anlık koşullar",
        Key::WxWind10m => "Rüzgâr 10 m",
        Key::WxWind80m => "Rüzgâr 80 m",
        Key::WxWind120m => "Rüzgâr 120 m",
        Key::WxWindDir => "Rüzgâr yönü",
        Key::WxGust => "Hamle",
        Key::WxRain => "Yağış olasılığı",
        Key::WxTemp => "Sıcaklık",
        Key::WxVisibility => "Görüş",
        Key::WxLowCloud => "Alçak bulut",
        Key::WxKp => "Kp indeksi",
        Key::WxSats => "Görünür uydu",
        Key::WxSunTimes => "Gün doğumu / batımı",
        Key::WxHourlyTitle => "Saatlik tahmin (48 sa)",
        Key::WxColTime => "Saat",
        Key::WxColStatus => "Durum",
        Key::WxColWind => "Rüzgâr",
        Key::WxColGust => "Hamle",
        Key::WxColRain => "Yağış",
        Key::WxColTemp => "Sıcaklık",
        Key::WxColCloud => "Bulut",
        Key::WxColKp => "Kp",
        Key::WxColSats => "Uydu",
        Key::WxAirspaceHereTitle => "Bu konumdaki hava sahası",
        Key::WxAirspaceLayerOff => "Hava sahası katmanı kapalı.",
        Key::WxAirspaceLoading => "Hava sahası verisi yükleniyor…",
        Key::WxAirspaceNoCountryData => "Bu ülke için openAIP hava sahası verisi bulunmuyor.",
        Key::WxAirspaceAboveFlightAlt => "(uçuş irtifasının üstünde)",
        Key::AirspaceToggleLabel => "Hava sahası",
        Key::PlanAirspaceCheckTitle => "Hava sahası kontrolü",
        Key::PlanAirspaceNoIssues => "Bilinen hava sahası çakışması yok (openAIP).",
        Key::PlanAirspaceNoMission => "Kontrol için görev noktası ekleyin.",
        Key::PlanAirspaceNoData => "Bu bölge için hava sahası verisi yüklü değil.",
        Key::PlanAirspaceUnknownAltNote => "İrtifa bilinmiyor, tüm katmanlar gösterildi.",
        Key::PlanAirspaceCollapseBtn => "Daha az göster",
        Key::WxFooterKp => "Kp: NOAA SWPC",
        Key::WxFooterSats => "Uydu: CelesTrak",
        Key::WxFooterAirspace => "Hava sahası: © openAIP (CC BY-NC 4.0)",
        Key::SettingsTabWeather => "Hava ve hava sahası",
        Key::SettingsWeatherSubtitle => {
            "Bilgilendirme amaçlı uçuş havası, Kp, uydu ve openAIP hava sahası ayarları"
        }
        Key::SettingsWeatherGroupAccess => "Ağ ve veri erişimi",
        Key::SettingsWeatherEnableLabel => "Hava ve hava sahası erişimi",
        Key::SettingsWeatherEnableDesc => {
            "Bağlı aracın 0.01 dereceye yuvarlanmış konumuyla Open-Meteo, NOAA ve CelesTrak verilerini alır"
        }
        Key::SettingsWeatherAirspaceLabel => "Hava sahası harita katmanı",
        Key::SettingsWeatherAirspaceDesc => {
            "Uçuş ve Plan haritalarında openAIP bölgelerini ve görev uyarılarını gösterir"
        }
        Key::SettingsWeatherAutoDlLabel => "Hava sahası verisini otomatik indir",
        Key::SettingsWeatherAutoDlDesc => {
            "Araç konumuna 50 km mesafedeki ülkelerin openAIP dosyalarını indirir"
        }
        Key::SettingsWeatherGroupUnits => "Birimler ve profil",
        Key::SettingsWeatherWindUnitLabel => "Rüzgâr birimi",
        Key::SettingsWeatherWindUnitDesc => {
            "Hava sayfası ve uçuş çipinde kullanılan rüzgâr hızı birimi"
        }
        Key::SettingsWeatherTempUnitLabel => "Sıcaklık birimi",
        Key::SettingsWeatherTempUnitDesc => "Hava sayfasında kullanılan sıcaklık birimi",
        Key::SettingsWeatherFlightAltDesc => {
            "En yakın rüzgâr irtifa bandını seçmek için kullanılır (10 / 80 / 120 m)"
        }
        Key::SettingsWeatherGroupLimits => "Uçuş limitleri",
        Key::SettingsWeatherLimitMaxWind => "Maks rüzgâr",
        Key::SettingsWeatherLimitMaxGust => "Maks hamle",
        Key::SettingsWeatherLimitMaxRain => "Maks yağış olasılığı",
        Key::SettingsWeatherLimitMinTemp => "Min sıcaklık",
        Key::SettingsWeatherLimitMaxTemp => "Maks sıcaklık",
        Key::SettingsWeatherLimitMinVis => "Min görüş",
        Key::SettingsWeatherLimitMaxKp => "Maks Kp",
        Key::SettingsWeatherLimitMinSats => "Min görünür uydu",
        Key::SettingsWeatherGroupSources => "Veri kaynakları ve atıflar",
        Key::GnssIntegrityLabel => "GNSS bütünlüğü",
        Key::GnssLevelNormal => "Normal",
        Key::GnssLevelSuspicious => "Şüpheli",
        Key::GnssLevelHigh => "Yüksek şüphe",
        Key::GnssDisclaimer => "Bilgi amaçlıdır; kesin tespit değildir.",
        Key::GnssNoReasons => "Aktif anomali belirtisi yok.",
        // Vehicle-side signing ports
        Key::SigningPortsCardTitle => "Araç tarafı",
        Key::SigningPortsConnectPrompt => "Bağlanın ve parametreleri yükleyin",
        Key::SigningPortsConnSigned => "Bu bağlantı: imzalı",
        Key::SigningPortsConnUnsigned => "Bu bağlantı: imzasız",
        Key::SigningPortsEmpty => "Telemetri portu (MAVn / SERIALx) parametresi bulunamadı.",
        Key::SigningPortsAcceptsUnsignedYes => "Evet",
        Key::SigningPortsAcceptsUnsignedNo => "Hayır",
        Key::SigningPortsAcceptsUnsignedUnknown => "Bilinmiyor",
        Key::SigningPortsAcceptsUnsignedDanger => {
            "Bu port imza açıkken de imzasız komut kabul ediyor"
        }
        Key::SigningPortsCloseBtn => "Kapat",
        Key::SigningPortsTagUnicast => "Unicast",
        Key::SigningPortsTagNoForward => "İletim yok",
        Key::SigningPortsOnlyGcsOn => "Açık",
        Key::SigningPortsOnlyGcsOff => "Kapalı",
        Key::SigningPortsOnlyGcsUnknown => "Bilinmiyor",
        Key::SigningPortsSysidUnknown => "GCS sistem ID: veri yok",
        Key::SigningPortsMultiGcsHelp => {
            "İki ekip yer istasyonu kullanıyorsanız, ikisinin de failsafe için GCS sayılması adına aralık içinde farklı sysid kullanın."
        }
        Key::SigningPortsRebootNotice => "Değişiklikler araç yeniden başlatılınca geçerli olur.",
        Key::SigningPortsConfirmTitle => "İmzasız MAVLink2 kabulünü kapat",
        Key::SigningPortsRebootBanner => {
            "Yeniden başlatma gerekli: değişiklik araç yeniden başlatılınca geçerli olur."
        }
        Key::SigningPortsWriting => "Doğrulanıyor…",
        Key::SigningPortsChannel0Note => {
            "İlk MAVLink kanalı (genelde USB) imza açıkken de imzasız paketleri her zaman kabul eder; bu kabloyu fiziksel olarak koruyun."
        }
        Key::SigningPortsNeedSignedLink => {
            "Önce bu bağlantıyı imzalı yapın: imzasız bağlantıdayken kapatmak, yeniden başlatmadan sonra bu istasyonu araçtan kilitleyebilir."
        }
    }
}
