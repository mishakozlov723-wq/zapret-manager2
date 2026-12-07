use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Cursor},path::{Path,PathBuf},time::Duration};

#[derive(Serialize)]
pub struct StrategyList { version:String, strategies:Vec<String> }
fn versions_path()->Result<PathBuf,String> {super::settings::downloads_dir()}
pub(crate) fn latest_archive(base:&Path)->Result<(PathBuf,String),String> {
 let mut found=Vec::new();
 for entry in fs::read_dir(base).map_err(|_|"Сначала скачай свежий Zapret на главной странице".to_string())? {
  let e=entry.map_err(|e|e.to_string())?; if !e.file_type().map_err(|e|e.to_string())?.is_dir(){continue}
  let n=e.file_name().to_string_lossy().to_string();let Some((tag,time))=n.rsplit_once('-') else {continue};
  if tag.is_empty()||!tag.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){continue}
  if let Ok(t)=time.parse::<u64>() {let p=e.path().join("release.zip");if p.is_file(){found.push((t,p,tag.to_string()));}}
 }
 found.sort_by_key(|x|x.0);let (_,path,tag)=found.pop().ok_or("Сначала скачай свежий Zapret на главной странице")?;Ok((path,tag))
}
fn archive_scripts(data:&[u8])->Result<(String,Vec<String>),String>{
 let mut z=zip::ZipArchive::new(Cursor::new(data)).map_err(|_|"Не удалось прочитать архив")?;
 if z.len()>5000{return Err("Слишком много файлов в архиве".into())}
 let mut top=String::new();let mut names=Vec::new();let mut total=0u64;
 for i in 0..z.len(){let f=z.by_index(i).map_err(|e|e.to_string())?;let name=f.name();
  if name.contains('\\')||name.contains(':')||name.starts_with('/')||name.split('/').filter(|x|!x.is_empty()).any(|x|x=="."||x==".."||x.ends_with('.')||x.ends_with(' '))||f.enclosed_name().is_none()||f.unix_mode().map_or(false,|m|m&0o170000==0o120000){return Err("Небезопасный архив".into())}
  total=total.checked_add(f.size()).ok_or("Архив слишком велик")?;if total>200*1024*1024{return Err("Архив слишком велик".into())}
  let mut parts=name.split('/');let first=parts.next().unwrap_or("");if first.is_empty(){return Err("Неверная структура архива".into())}if top.is_empty(){top=first.into()}else if top!=first{return Err("Неожиданная структура архива".into())}
  if let (Some(file),None)=(parts.next(),parts.next()){if file.to_lowercase().starts_with("general")&&file.to_lowercase().ends_with(".bat")&& !file.contains(['\r','\n','\"']){names.push(file.to_string());}}
 }
 names.sort();if names.is_empty(){return Err("Стратегии в архиве не найдены".into())}Ok((top,names))
}
fn load_archive()->Result<(PathBuf,String,Vec<u8>),String>{let (p,tag)=latest_archive(&versions_path()?)?;let data=fs::read(&p).map_err(|e|e.to_string())?;if data.len()>40*1024*1024{return Err("Архив слишком велик".into())}Ok((p,tag,data))}
/// YouTube WS from the official service.bat 2.x in its default mode (ws-disorder): its own profile for googlevideo.
fn youtube_ws(lua:&str)->(String,String){
 let opts=format!("--wf-tcp-empty=1 --ipcache-hostname=1 --lua-init=@\"{lua}wssize-compensate.lua\" --lua-init=@\"{lua}wssize-retry.lua\"");
 let profile="--name=GooglevideoWS --filter-tcp=443 --hostlist-domains=googlevideo.com --payload=all --in-range=-s1 --lua-desync=wssize_first_retry --lua-desync=wssize_compensate --in-range=x --lua-desync=wssize:wsize=1:scale=1 --payload=tls_client_hello --lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero --new".to_string();
 (opts,profile)
}
/// Arguments of a general*.bat: everything after "%BIN%winws2.exe" (Zapret 2.x) or "%BIN%winws.exe" (1.x),
/// with the folders and settings filled in. `root` is the unpacked release folder the service runs from.
fn command_from_script(s:&str,root:&str,gt:&str,gu:&str)->Result<String,String>{
 let (marker,v2)=if s.contains("%BIN%winws2.exe\""){("%BIN%winws2.exe\"",true)}else{("%BIN%winws.exe\"",false)};
 let pos=s.find(marker).ok_or("Неизвестный формат стратегии")?;
 let tail=&s[pos+marker.len()..];let mut lines=Vec::new();
 for l in tail.lines(){
  let t=l.trim();
  // 2.x puts empty lines between blocks of one ^-continued command; cmd skips them as well.
  if t.is_empty(){if lines.is_empty(){break}continue}
  if !t.starts_with("--")&&!t.starts_with('%')&&!lines.is_empty(){return Err("Неизвестный формат команды стратегии".into())}
  let continued=t.ends_with('^');lines.push(t.trim_end_matches('^').trim());if !continued{break}
 }
 if lines.is_empty() {return Err("Пустая стратегия".into())}
 let raw=lines.join(" ");if raw.contains(['\r','\n','&','|','<','>'])||raw.matches('"').count()%2!=0{return Err("Неподдерживаемые параметры стратегии".into())}
 if root.contains(['"','\r','\n','%']){return Err("Недопустимый путь установки".into())}
 let bin=format!("{}\\bin\\",root);let lists=format!("{}\\lists\\",root);let lua=format!("{}\\lua\\",root);
 let (ws_opts,ws_profile)=if v2 {youtube_ws(&lua)} else {(String::new(),String::new())};
 let game=if gt!="12" {gt} else {gu};
 let args=raw.replace("%BIN%",&bin).replace("%LISTS%",&lists).replace("%LUA%",&lua).replace("%GameFilterTCP%",gt).replace("%GameFilterUDP%",gu).replace("%GameFilter%",game).replace("%YoutubeWSOptions%",&ws_opts).replace("%YoutubeWSProfile%",&ws_profile);
 if args.contains('%'){return Err("Эта стратегия использует неподдерживаемые настройки".into())}
 // As in the official service.bat: winws2 must work from bin, where blobs.lua looks for its .bin files.
 Ok(if v2 {format!("--chdir {args}")} else {args})
}
fn strategy_arguments(data:&[u8],root:&str,name:&str,dest:&Path)->Result<String,String>{
 let mut z=zip::ZipArchive::new(Cursor::new(data)).map_err(|e|e.to_string())?;let mut f=z.by_name(&format!("{root}/{name}")).map_err(|_|"Стратегия не найдена")?;
 if f.size()>100_000{return Err("Стратегия слишком велика".into())}let mut s=String::new();f.read_to_string(&mut s).map_err(|e|e.to_string())?;
 let (gt,gu)=super::settings::game_ports(&super::settings::load());
 command_from_script(&s,&dest.to_string_lossy(),gt,gu)
}
#[tauri::command]
pub async fn strategies()->Result<StrategyList,String>{tauri::async_runtime::spawn_blocking(||{let (_,tag,data)=load_archive()?;let (_,names)=archive_scripts(&data)?;Ok(StrategyList{version:tag,strategies:names})}).await.map_err(|e|e.to_string())?}
#[cfg(windows)]
fn official_hash(zip:&Path,tag:&str,data:&[u8])->Result<String,String>{
 // The SHA-256 saved at download time (checked against GitHub back then): connecting needs no network at all.
 let actual=format!("{:x}",Sha256::digest(data));
 let mark=zip.with_file_name("release.sha256");
 if let Ok(saved)=fs::read_to_string(&mark){
  if saved.trim().eq_ignore_ascii_case(&actual){return Ok(actual)}
  return Err("Скачанный архив Zapret повреждён. Скачайте его заново на главной.".into());
 }
 // Downloaded by an older app version: check once on the normal release page (no API limit), then remember.
 let agent=super::https_agent(Duration::from_secs(20))?;
 let page=format!("https://github.com/Flowseal/zapret-discord-youtube/releases/expanded_assets/{tag}");
 let html=super::net::get_text(&agent,&page).map_err(|e|format!("Не удалось проверить архив на GitHub: {}",e.message))?;
 let href=format!("/releases/download/{tag}/zapret-discord-youtube-{tag}.zip\"");
 let hash=super::net::digest_after(&html,&href).ok_or("Не удалось проверить архив на GitHub. Скачайте Zapret заново на главной.")?;
 if hash!=actual{return Err("Архив не совпадает с официальным релизом".into())}
 let _=fs::write(&mark,&actual);
 Ok(actual)
}
#[cfg(windows)]
pub(crate) fn powershell(script:&str,elevated:bool)->Result<String,String>{
 use base64::{engine::general_purpose::STANDARD,Engine as _};use std::{process::Command,os::windows::process::CommandExt};
 let encode=|s:&str|STANDARD.encode(s.encode_utf16().flat_map(|v|v.to_le_bytes()).collect::<Vec<u8>>());
 let mut gz=flate2::write::GzEncoder::new(Vec::new(),flate2::Compression::default());
 std::io::Write::write_all(&mut gz,script.as_bytes()).map_err(|e|e.to_string())?;
 let compressed=STANDARD.encode(gz.finish().map_err(|e|e.to_string())?);
 let unpacker=format!("$b=[Convert]::FromBase64String('{compressed}');$m=New-Object IO.MemoryStream(,$b);$g=New-Object IO.Compression.GZipStream($m,[IO.Compression.CompressionMode]::Decompress);$r=New-Object IO.StreamReader($g,[Text.Encoding]::UTF8);. ([ScriptBlock]::Create($r.ReadToEnd()))");
 let encoded=encode(&unpacker);
 let mut cmd=Command::new("powershell.exe");cmd.args(["-NoProfile","-NonInteractive"]);
 if elevated {
  let launcher=format!("try {{$p=Start-Process powershell.exe -ArgumentList '-NoProfile','-NonInteractive','-WindowStyle','Hidden','-EncodedCommand','{encoded}' -WindowStyle Hidden -Verb RunAs -Wait -PassThru; exit $p.ExitCode}} catch {{exit 90}}");
  cmd.args(["-Command",&launcher]);
 } else {cmd.args(["-EncodedCommand",&encoded]);}
 let result=cmd.creation_flags(0x08000000).output().map_err(|e|e.to_string())?;
 if result.status.success(){return Ok(String::from_utf8_lossy(&result.stdout).trim().to_string())}
 if std::env::var("ZAPRET_SERVICE_TEST").as_deref()==Ok("1") { eprintln!("PowerShell status {:?}; stderr: {}; stdout: {}",result.status.code(),String::from_utf8_lossy(&result.stderr),String::from_utf8_lossy(&result.stdout)); }
 Err(match result.status.code(){Some(10)=>"Старый Zapret ещё запущен или включён его автозапуск. Сначала отключи старую службу на главной.",Some(11)=>"Обнаружен другой работающий winws. Останови его вручную, затем повтори.",Some(12)=>"Найдена чужая служба с именем менеджера. Ничего не изменено.",Some(13)=>"Ошибка проверки официального архива или защищённой папки.",Some(14)=>"Служба не запустилась. Проверь, не мешают ли другие программы или антивирус.",Some(15)=>"Сначала выбери стратегию и подключи её.",Some(17)=>"Ни одна стратегия не открыла YouTube и Discord. Проверьте предупреждения на главной (DNS, VPN) или выберите стратегию вручную.",Some(16)=>"Антивирус удалил или заблокировал файлы Zapret (winws2.exe / winws.exe). Добавьте папку службы из Настроек в исключения антивируса и нажмите «Подключить» ещё раз.",Some(90)=>"Подтверждение администратора отменено или не получено.",_=>"Windows не смогла выполнить операцию. Проверь состояние службы."}.into())
}
#[cfg(windows)]
fn run_action(action:&str,name:Option<String>)->Result<String,String>{
 use base64::{engine::general_purpose::STANDARD,Engine as _};
 let mut payload=serde_json::json!({"action":action});
 let mut domains:Vec<String>=Vec::new();
 if action=="auto_on"||action=="auto_off" {
  // Not connected: only remember the choice, it is applied on the next connect (no admin prompt).
  let (running,_)=service_state()?;
  if !running {let mut s=super::settings::load();s.autostart=Some(action=="auto_on");super::settings::save(&s)?;return Ok("Готово".into())}
 }
 if action=="disconnect" {
  // Remember the current autostart choice once (settings from older versions do not have it).
  let mut s=super::settings::load();
  if s.autostart.is_none(){if let Ok((_,auto))=service_state(){s.autostart=Some(auto);let _=super::settings::save(&s);}}
 }
 let mut extra=String::new();
 if action=="connect"||action=="autopick" {
  let (zip,tag,data)=load_archive()?;let hash=official_hash(&zip,&tag,&data)?;let (root,names)=archive_scripts(&data)?;
  let s=super::settings::load();domains=super::settings::clean_domains(&s.domains)?;let exclude=super::settings::clean_domains(&s.exclude)?;
  let base=super::settings::install_base()?;let dest=base.join(&hash).join(&root);
  // Default base is handled inside the script; only a custom folder is passed (and re-validated there).
  let custom=s.install.as_ref().map(|_|base.to_string_lossy().to_string());
  let ipset=super::settings::ipset_file().ok().filter(|p|p.is_file()).map(|p|p.to_string_lossy().to_string());
  extra=super::settings::extra_key(&s);
  if action=="connect" {
   let name=name.ok_or("Выбери стратегию")?;if !names.contains(&name){return Err("Стратегия не найдена".into())}
   let args=strategy_arguments(&data,&root,&name,&dest)?;
   payload=serde_json::json!({"action":action,"source":zip.to_string_lossy(),"sha":hash,"root":root,"strategy":name,"args":args,"base":custom,"domains":domains,"exclude":exclude,"ipset":ipset,"auto":s.autostart});
  } else {
   // Plain general first, then the ALT variants. The list is too long for a command line, so it goes
   // through a file whose SHA-256 the elevated script checks before using it.
   let mut order=names.clone();order.sort_by_key(|n|n.contains('('));
   let list:Vec<serde_json::Value>=order.iter().filter_map(|n|strategy_arguments(&data,&root,n,&dest).ok().map(|a|serde_json::json!({"name":n,"args":a}))).collect();
   if list.is_empty(){return Err("Нет подходящих стратегий".into())}
   let body=serde_json::to_vec(&serde_json::json!({"items":list})).map_err(|e|e.to_string())?;
   let list_file=super::settings::data_path("pick-list.json")?;fs::write(&list_file,&body).map_err(|e|e.to_string())?;
   let progress=super::settings::data_path("pick-progress.txt")?;let _=fs::write(&progress,"");
   payload=serde_json::json!({"action":action,"source":zip.to_string_lossy(),"sha":hash,"root":root,"strategy":"","args":"","list":list_file.to_string_lossy(),"listsha":format!("{:x}",Sha256::digest(&body)),"progress":progress.to_string_lossy(),"base":custom,"domains":domains,"exclude":exclude,"ipset":ipset,"auto":s.autostart});
  }
 }
 let payload=STANDARD.encode(serde_json::to_vec(&payload).map_err(|e|e.to_string())?);
 let script=include_str!("control.ps1").replace("__PAYLOAD__",&payload);
 powershell(&script,true)?;
 if action=="connect"||action=="autopick" {super::settings::mark_applied(&domains,&extra);}
 if action=="autopick" {
  let text=super::settings::data_path("pick-progress.txt").ok().and_then(|p|fs::read_to_string(p).ok()).unwrap_or_default();
  if let Some(n)=text.trim().strip_prefix("ok|"){return Ok(n.to_string())}
 }
 if action=="auto_on"||action=="auto_off" {let mut s=super::settings::load();s.autostart=Some(action=="auto_on");let _=super::settings::save(&s);}
 Ok("Готово".into())
}
/// (running, automatic) of our service, read without admin rights.
#[cfg(windows)]
fn service_state()->Result<(bool,bool),String>{
 let script=r#"$s=Get-Service -Name ZapretManagerWinws -ErrorAction SilentlyContinue;$p=Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Services\ZapretManagerWinws' -ErrorAction SilentlyContinue;$a=[int][bool]($s -and $s.Status -eq 'Running');$b=[int][bool]($p -and $p.Start -eq 2);"$a$b""#;
 let text=powershell(script,false)?;let b=text.as_bytes();
 Ok((b.first()==Some(&b'1'),b.get(1)==Some(&b'1')))
}
/// Delete unpacked old versions (they live in an admin-only folder, so one UAC prompt).
#[cfg(windows)]
pub(crate) fn cleanup(shas:&[String])->Result<(),String>{
 use base64::{engine::general_purpose::STANDARD,Engine as _};
 let s=super::settings::load();let base=super::settings::install_base()?;
 let custom=s.install.as_ref().map(|_|base.to_string_lossy().to_string());
 let payload=serde_json::json!({"action":"cleanup","remove":shas,"base":custom});
 let payload=STANDARD.encode(serde_json::to_vec(&payload).map_err(|e|e.to_string())?);
 powershell(&include_str!("control.ps1").replace("__PAYLOAD__",&payload),true)?;
 Ok(())
}
#[tauri::command]
pub async fn strategy_action(action:String,name:Option<String>)->Result<String,String>{
 if !["connect","autopick","disconnect","auto_on","auto_off","kill_foreign"].contains(&action.as_str()){return Err("Неизвестное действие".into())}
 tauri::async_runtime::spawn_blocking(move||{
  #[cfg(windows)] {run_action(&action,name)}
  #[cfg(not(windows))] {let _=(action,name);Err("Доступно только в Windows".into())}
 }).await.map_err(|e|e.to_string())?
}
/// "3/19|general (ALT2).bat" while auto-pick runs, "ok|name" when it found one.
#[tauri::command]
pub async fn pick_progress()->Result<String,String>{tauri::async_runtime::spawn_blocking(||->Result<String,String>{
 Ok(super::settings::data_path("pick-progress.txt").ok().and_then(|p|fs::read_to_string(p).ok()).unwrap_or_default())
}).await.map_err(|e|e.to_string())?}

// Any HTTP answer means the site is reachable; only a failed connection (DPI cut it) counts as blocked.
fn reachable(agent:&ureq::Agent,url:&str)->bool{
 match agent.get(url).set("User-Agent","Mozilla/5.0").call(){Ok(_)=>true,Err(ureq::Error::Status(_,_))=>true,Err(_)=>false}
}
/// Quiet background check while connected: do YouTube (site and video servers) and Discord still open?
#[tauri::command]
pub async fn check_access()->Result<serde_json::Value,String>{tauri::async_runtime::spawn_blocking(||->Result<serde_json::Value,String>{
 let agent=super::https_agent(Duration::from_secs(8))?;
 let yt=reachable(&agent,"https://www.youtube.com/generate_204")&&reachable(&agent,"https://redirector.googlevideo.com/report_mapping");
 let dc=reachable(&agent,"https://discord.com/api/v9/gateway");
 Ok(serde_json::json!({"youtube":yt,"discord":dc}))
}).await.map_err(|e|e.to_string())?}

#[tauri::command]
pub async fn strategy_status()->Result<serde_json::Value,String>{tauri::async_runtime::spawn_blocking(||{
 #[cfg(windows)] {
 let script=r#"$s=Get-CimInstance Win32_Service -Filter "Name='ZapretManagerWinws'";if(!$s){'{"present":false}';exit};$p=Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Services\ZapretManagerWinws' -ErrorAction SilentlyContinue;@{present=$true;running=($s.State -eq 'Running');automatic=($p.Start -eq 2);strategy=$p.ZapretManagerStrategy;owned=($p.ZapretManagerOwner -eq 'RetockerZapretManager')}|ConvertTo-Json -Compress"#;
 let text=powershell(script,false)?;serde_json::from_str(&text).map_err(|e|format!("Не удалось прочитать состояние службы: {e}"))
 }
 #[cfg(not(windows))] {Err("Доступно только в Windows".into())}
 }).await.map_err(|e|e.to_string())?}

// DNS that returns nothing or a local/private address for a public site means the provider tampers with it;
// no winws strategy can fix that, so the UI must say so instead of letting the user cycle strategies.
fn classify_dns(result:std::io::Result<Vec<std::net::IpAddr>>)->&'static str{
 match result {
  Err(_)=>"blocked",
  Ok(v) if v.is_empty()=>"blocked",
  Ok(v) if v.iter().all(|ip|match ip{std::net::IpAddr::V4(a)=>a.is_loopback()||a.is_private()||a.is_unspecified()||a.is_link_local(),std::net::IpAddr::V6(a)=>a.is_loopback()||a.is_unspecified()})=>"spoofed",
  Ok(_)=>"ok",
 }
}
#[cfg_attr(not(windows),allow(dead_code))]
fn dns_state(host:&str)->&'static str{use std::net::ToSocketAddrs;classify_dns((host,443).to_socket_addrs().map(|a|a.map(|s|s.ip()).collect()))}

/// One read-only snapshot for the whole UI: old service, manager service, stray winws, conflicting apps,
/// downloaded version and DNS health. Nothing is changed.
#[tauri::command]
pub async fn overview()->Result<serde_json::Value,String>{tauri::async_runtime::spawn_blocking(||{
 #[cfg(windows)] {
  let text=powershell(include_str!("overview.ps1"),false)?;
  let mut value:serde_json::Value=serde_json::from_str(&text).map_err(|e|format!("Не удалось прочитать состояние: {e}"))?;
  let obj=value.as_object_mut().ok_or("Неверный ответ проверки")?;
  obj.insert("downloaded".into(),match versions_path().and_then(|p|latest_archive(&p)){Ok((_,tag))=>tag.into(),Err(_)=>serde_json::Value::Null});
  obj.insert("autostart".into(),match super::settings::load().autostart{Some(v)=>v.into(),None=>serde_json::Value::Null});
  obj.insert("dns".into(),serde_json::json!({"youtube":dns_state("www.youtube.com"),"discord":dns_state("discord.com")}));
  Ok(value)
 }
 #[cfg(not(windows))] {Err("Доступно только в Windows".into())}
}).await.map_err(|e|e.to_string())?}

#[cfg(test)] mod dns_tests {
 use super::classify_dns;use std::net::IpAddr;
 fn ips(v:&[&str])->std::io::Result<Vec<IpAddr>>{Ok(v.iter().map(|s|s.parse().unwrap()).collect())}
 #[test] fn detects_tampered_dns(){
  assert_eq!(classify_dns(Err(std::io::Error::new(std::io::ErrorKind::NotFound,"nx"))),"blocked");
  assert_eq!(classify_dns(ips(&[])),"blocked");
  assert_eq!(classify_dns(ips(&["127.0.0.1"])),"spoofed");
  assert_eq!(classify_dns(ips(&["10.10.34.35","0.0.0.0"])),"spoofed");
  assert_eq!(classify_dns(ips(&["142.250.74.110"])),"ok");
  assert_eq!(classify_dns(ips(&["127.0.0.1","142.250.74.110"])),"ok");
 }
}
#[cfg(test)] mod script_tests {
 use super::command_from_script;
 // Shortened copy of general.bat from Zapret 2.0.0: empty lines inside the command, Lua and YouTube WS variables.
 const V2:&str=r#"@echo off
cd /d "%~dp0"
call service.bat load_youtube_ws
set "BIN=%~dp0bin\"
set "LISTS=%~dp0lists\"
set "LUA=%~dp0lua\"
cd /d %BIN%

start "zapret: %~n0" /min "%BIN%winws2.exe" --wf-tcp-out=80,443,%GameFilterTCP% --wf-udp-out=443,%GameFilterUDP% %YoutubeWSOptions% ^

--lua-init=@"%LUA%blobs.lua" ^
--lua-init=@"%LUA%zapret-lib.lua" ^

--template=h ^
--hostlist-exclude="%LISTS%list-exclude.txt" --hostlist-exclude="%LISTS%list-exclude-user.txt" ^
--new ^

%YoutubeWSProfile% ^
--name="Domain Quic" ^
--filter-udp=443 ^
--hostlist="%LISTS%list-general.txt"         --hostlist="%LISTS%list-general-user.txt" ^
--lua-desync=fake:blob=quic_google:repeats=6 ^
--new ^

--name="GameFilter UDP" ^
--filter-udp=%GameFilterUDP% ^
--lua-desync=fake:blob=ACTIVE_GAME:repeats=12:payload=all
"#;
 const V1:&str="start \"zapret: %~n0\" /min \"%BIN%winws.exe\" --wf-tcp=80,443,%GameFilterTCP% --wf-udp=443,%GameFilterUDP% ^\n--filter-udp=443 --hostlist=\"%LISTS%list-general.txt\" --dpi-desync=fake --new ^\n--filter-tcp=80 --dpi-desync=fake\n\necho done\n";
 #[test] fn parses_zapret2_script(){
  let a=command_from_script(V2,"C:\\Z\\r","12","1024-65535").unwrap();
  assert!(a.starts_with("--chdir --wf-tcp-out=80,443,12 --wf-udp-out=443,1024-65535 --wf-tcp-empty=1 --ipcache-hostname=1 --lua-init=@\"C:\\Z\\r\\lua\\wssize-compensate.lua\""),"{a}");
  assert!(a.contains("--lua-init=@\"C:\\Z\\r\\lua\\blobs.lua\" --lua-init=@\"C:\\Z\\r\\lua\\zapret-lib.lua\" --template=h"),"{a}");
  assert!(a.contains("--new --name=GooglevideoWS --filter-tcp=443"),"{a}");
  assert!(a.contains("--hostlist=\"C:\\Z\\r\\lists\\list-general.txt\""),"{a}");
  assert!(a.ends_with("--filter-udp=1024-65535 --lua-desync=fake:blob=ACTIVE_GAME:repeats=12:payload=all"),"{a}");
  assert!(!a.contains('%') && !a.contains('^'),"{a}");
 }
 #[test] fn parses_zapret1_script(){
  let a=command_from_script(V1,"C:\\Z\\r","12","12").unwrap();
  assert_eq!(a,"--wf-tcp=80,443,12 --wf-udp=443,12 --filter-udp=443 --hostlist=\"C:\\Z\\r\\lists\\list-general.txt\" --dpi-desync=fake --new --filter-tcp=80 --dpi-desync=fake");
 }
 #[test] fn rejects_unknown_scripts(){
  assert!(command_from_script("echo hi","C:\\Z","12","12").is_err());
  assert!(command_from_script("start \"x\" \"%BIN%winws2.exe\" --a=%Unknown%","C:\\Z","12","12").is_err());
  assert!(command_from_script("start \"x\" \"%BIN%winws2.exe\" --a=1","C:\\Z\\%x%","12","12").is_err());
 }
}
#[cfg(test)] mod tests {use super::*;#[test] fn parse_all_real_strategies(){let data=std::fs::read(std::env::var("ZAPRET_TEST_ZIP").unwrap()).unwrap();let (root,names)=archive_scripts(&data).unwrap();assert!(names.len()>5);for name in names {strategy_arguments(&data,&root,&name,Path::new("C:\\Program Files\\Zapret Manager\\version")).unwrap_or_else(|e|panic!("{name}: {e}"));}}}

#[cfg(all(test,windows))]
mod windows_integration {
 use super::*;
 use base64::{engine::general_purpose::STANDARD,Engine as _};
 fn invoke(payload:serde_json::Value)->Result<String,String>{let p=STANDARD.encode(serde_json::to_vec(&payload).unwrap());powershell(&include_str!("control.ps1").replace("__PAYLOAD__",&p),false)}
 #[test] fn isolated_runner_service_lifecycle(){
  if std::env::var("ZAPRET_SERVICE_TEST").as_deref()!=Ok("1") || std::env::var("GITHUB_ACTIONS").as_deref()!=Ok("true") {return}
  let exists=powershell("if (Get-Service -Name ZapretManagerWinws -ErrorAction SilentlyContinue) {exit 1} else {exit 0}",false);assert!(exists.is_ok(),"test requires no pre-existing manager service");
  struct Guard;impl Drop for Guard{fn drop(&mut self){let _=powershell("Stop-Service -Name ZapretManagerWinws -ErrorAction SilentlyContinue; sc.exe delete ZapretManagerWinws | Out-Null; exit 0",false);}}
  let _guard=Guard;
  let path=PathBuf::from(std::env::var("ZAPRET_TEST_ZIP").unwrap());let data=fs::read(&path).unwrap();let hash=format!("{:x}",Sha256::digest(&data));
  let (root,names)=archive_scripts(&data).unwrap();let name=names.iter().find(|s|s.as_str()=="general.bat").unwrap();let dest=PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join("Zapret Manager").join("versions").join(&hash).join(&root);let args=strategy_arguments(&data,&root,name,&dest).unwrap();
  invoke(serde_json::json!({"action":"connect","source":path,"sha":hash,"root":root,"strategy":name,"args":args})).expect("real service connect");
  let status=powershell("$s=Get-CimInstance Win32_Service -Filter \"Name='ZapretManagerWinws'\"; $s | Select-Object State,StartMode,ExitCode,ServiceSpecificExitCode,ProcessId,PathName | ConvertTo-Json -Compress",false).unwrap(); eprintln!("Service details: {}",status);
  powershell("$s=Get-CimInstance Win32_Service -Filter \"Name='ZapretManagerWinws'\"; $p=Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ZapretManagerWinws'; if ($s.State -ne 'Running' -or $p.Start -ne 3) { exit 1 }",false).expect("running manual service");
  invoke(serde_json::json!({"action":"auto_on"})).expect("enable autostart");
  powershell("$s=Get-CimInstance Win32_Service -Filter \"Name='ZapretManagerWinws'\"; $p=Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ZapretManagerWinws'; if ($p.Start -ne 2) {exit 1}",false).expect("autostart is automatic");
  let alt=names.iter().find(|s|s.as_str()=="general (ALT).bat").unwrap();let alt_args=strategy_arguments(&data,&root,alt,&dest).unwrap();
  invoke(serde_json::json!({"action":"connect","source":path,"sha":hash,"root":root,"strategy":alt,"args":alt_args})).expect("switch strategy");
  powershell("$p=Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ZapretManagerWinws'; if ($p.Start -ne 2 -or $p.ZapretManagerStrategy -ne 'general (ALT).bat') {exit 1}",false).expect("switch preserved autostart");
  invoke(serde_json::json!({"action":"auto_off"})).expect("disable autostart");
  invoke(serde_json::json!({"action":"disconnect"})).expect("disconnect");
  powershell("$s=Get-CimInstance Win32_Service -Filter \"Name='ZapretManagerWinws'\"; $p=Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\ZapretManagerWinws'; if ($s.State -ne 'Stopped' -or $p.Start -ne 3) {exit 1}",false).expect("stopped and manual");
 }
}

#[cfg(all(test,windows))]
mod stored_hash_tests {
 use super::*;
 #[test] fn connect_uses_saved_hash_without_network(){
  let dir=std::env::temp_dir().join(format!("zm-hash-{}",std::process::id()));let _=fs::remove_dir_all(&dir);fs::create_dir_all(&dir).unwrap();
  let zip=dir.join("release.zip");fs::write(&zip,b"zip").unwrap();
  let sha=format!("{:x}",Sha256::digest(b"zip"));fs::write(dir.join("release.sha256"),&sha).unwrap();
  assert_eq!(official_hash(&zip,"0.0.0-test",b"zip").unwrap(),sha);
  assert!(official_hash(&zip,"0.0.0-test",b"other").is_err());
  let _=fs::remove_dir_all(&dir);
 }
}
