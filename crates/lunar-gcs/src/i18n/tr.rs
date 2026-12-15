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
        Key::SettingsMapGroupCache => "Çevrimdışı önbellek",
        Key::SettingsMapTileCacheLabel => "Karo önbelleği",
        Key::SettingsMapTileCacheDesc => "Diskte saklanan çevrimdışı harita karoları",
        Key::SettingsMapClearCache => "Önbelleği temizle",
        Key::SettingsMapCacheCleared => "Önbellek temizlendi",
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
    }
}
