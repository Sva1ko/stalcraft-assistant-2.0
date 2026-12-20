use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
};

pub struct Listener {
    pub child: Child,
    pub rx: Receiver<String>,
}

pub fn start_listener() -> Result<Listener, String> {
    #[cfg(windows)]
    {
        let script = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding
try {
    Add-Type -AssemblyName System.Speech
    $recognizers = [System.Speech.Recognition.SpeechRecognitionEngine]::InstalledRecognizers()
    $ru = $recognizers | Where-Object { $_.Culture.Name -eq 'ru-RU' } | Select-Object -First 1
    if (-not $ru) {
        [Console]::WriteLine('ERROR:В Windows не найден движок распознавания речи на русском языке (ru-RU). Установи компонент распознавания речи для русского языка в Параметры → Время и язык → Язык и регион → Русский → Языковые компоненты. Если компонента «Распознавание речи» нет в списке, стандартный движок Windows не поддерживает русский на этом ПК.')
        [Console]::Out.Flush()
        exit 2
    }
    $engine = [System.Speech.Recognition.SpeechRecognitionEngine]::new($ru)
    $engine.SetInputToDefaultAudioDevice()
    $grammar = New-Object System.Speech.Recognition.DictationGrammar
    $engine.LoadGrammar($grammar)
    $engine.add_SpeechRecognized({
        param($sender, $eventArgs)
        if ($eventArgs.Result.Confidence -ge 0.42) {
            [Console]::WriteLine('VOICE:' + $eventArgs.Result.Text)
            [Console]::Out.Flush()
        }
    })
    [Console]::WriteLine('READY')
    [Console]::Out.Flush()
    $engine.RecognizeAsync([System.Speech.Recognition.RecognizeMode]::Multiple)
    while ($true) { Start-Sleep -Milliseconds 250 }
} catch {
    [Console]::WriteLine('ERROR:' + $_.Exception.Message)
    [Console]::Out.Flush()
    exit 1
}
"#;
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Не удалось запустить голосовой модуль Windows: {e}"))?;
        let stdout = child.stdout.take().ok_or("Не удалось подключить вывод распознавания речи")?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => { if tx.send(line).is_err() { break; } }
                    Err(_) => break,
                }
            }
        });
        Ok(Listener { child, rx })
    }
    #[cfg(not(windows))]
    {
        Err("Голосовой помощник STAL сейчас поддерживается только в Windows.".into())
    }
}

pub fn speak(text: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Encode UTF-16 as Base64 so Russian text is passed safely through PowerShell.
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = base64(&bytes);
        let script = format!(
            r#"$ErrorActionPreference='Stop'
$t=[Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('{}'))
Add-Type -AssemblyName System.Speech
Add-Type -AssemblyName System
$s=New-Object System.Speech.Synthesis.SpeechSynthesizer
$s.Volume=100
$s.Rate=-1
$voices=@($s.GetInstalledVoices() | Where-Object {{$_.Enabled}})
$ru=$voices | Where-Object {{$_.VoiceInfo.Culture.Name -eq 'ru-RU'}} | Select-Object -First 1
if(-not $ru){{$ru=$voices | Where-Object {{$_.VoiceInfo.Culture.Name -like 'ru-*'}} | Select-Object -First 1}}
if($ru){{$s.SelectVoice($ru.VoiceInfo.Name)}}
$p=[IO.Path]::Combine([IO.Path]::GetTempPath(),[Guid]::NewGuid().ToString()+'.wav')
try {{
  $s.SetOutputToWaveFile($p)
  $s.Speak($t)
  $s.SetOutputToNull()
  $s.Dispose()
  [byte[]]$b=[IO.File]::ReadAllBytes($p)
  # PCM16 radio filter: narrow band, mild saturation and quiet static.
  $prev=0.0; $filtered=0.0; $seed=17
  for($i=44; $i+1 -lt $b.Length; $i+=2) {{
    $sample=[BitConverter]::ToInt16($b,$i)
    $hp=[double]$sample-$prev+0.88*$filtered
    $prev=[double]$sample; $filtered=$hp
    $v=[Math]::Max(-14500,[Math]::Min(14500,$hp*1.25))
    $seed=($seed*1103515245+12345) -band 0x7fffffff
    $noise=(($seed -band 255)-128)*0.10
    $v=[int][Math]::Round($v+$noise)
    $v=[Math]::Max(-32768,[Math]::Min(32767,$v))
    $bb=[BitConverter]::GetBytes([int16]$v)
    $b[$i]=$bb[0]; $b[$i+1]=$bb[1]
  }}
  [IO.File]::WriteAllBytes($p,$b)
  $player=New-Object System.Media.SoundPlayer($p)
  $player.PlaySync()
  $player.Dispose()
}} finally {{
  if(Test-Path $p){{Remove-Item $p -Force -ErrorAction SilentlyContinue}}
}}"#,
            encoded
        );
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = text;
}

#[cfg(windows)]
fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = *chunk.get(1).unwrap_or(&0) as u32;
        let c = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn parse_split_command(text: &str) -> Option<(f64, u32)> {
    let lower = text.to_lowercase()
        .replace("полтора миллиона", "1500000")
        .replace("полторы тысячи", "1500")
        .replace("полтора миллиона рублей", "1500000 рублей");
    if !["раздели", "подели", "рассчитай", "посчитай", "разделить", "поделить"].iter().any(|w| lower.contains(w)) {
        return None;
    }
    let (left, right) = lower.split_once(" на ")?;
    let amount = parse_ru_number(left)?;
    let members = parse_ru_number(right)?;
    if !amount.is_finite() || amount <= 0.0 || members < 1.0 || members > 1000.0 {
        return None;
    }
    Some((amount, members.round() as u32))
}

fn parse_ru_number(part: &str) -> Option<f64> {
    // Spoken kopecks are often recognized as a separate phrase:
    // "пять рублей пятьдесят копеек". Parse them as an exact decimal amount.
    let normalized = part.to_lowercase();
    let raw_tokens: Vec<&str> = normalized.split_whitespace().collect();
    if let Some(kopeck_index) = raw_tokens.iter().position(|t| t.starts_with("копе")) {
        let ruble_index = raw_tokens[..kopeck_index].iter().rposition(|t| t.starts_with("рубл"));
        let (ruble_words, kopeck_words) = if let Some(index) = ruble_index {
            (&raw_tokens[..index], &raw_tokens[index + 1..kopeck_index])
        } else {
            (&raw_tokens[..0], &raw_tokens[..kopeck_index])
        };
        let rubles = if ruble_words.is_empty() {
            0.0
        } else {
            parse_ru_number(&ruble_words.join(" "))?
        };
        let kopecks = parse_ru_number(&kopeck_words.join(" "))?;
        if !(0.0..100.0).contains(&kopecks) || kopecks.fract() != 0.0 {
            return None;
        }
        return Some(rubles + kopecks / 100.0);
    }
    let tokens: Vec<String> = part.split_whitespace()
        .map(|raw| raw.trim_matches(|c: char| !c.is_alphanumeric() && c != ',' && c != '.').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut total = 0.0_f64;
    let mut current = 0.0_f64;
    let mut found = false;
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        if token.chars().all(|c| c.is_ascii_digit()) {
            let mut digits = token.clone();
            // The first group may contain 1–3 digits; every following group
            // must contain exactly three digits (e.g. "1 500 000").
            let first_group_len = digits.len();
            while first_group_len <= 3
                && i + 1 < tokens.len()
                && tokens[i + 1].len() == 3
                && tokens[i + 1].chars().all(|c| c.is_ascii_digit())
            {
                i += 1;
                digits.push_str(&tokens[i]);
            }
            if let Ok(n) = digits.parse::<f64>() { current += n; found = true; }
            i += 1;
            continue;
        }
        if let Ok(n) = token.replace(',', ".").parse::<f64>() {
            current += n; found = true; i += 1; continue;
        }
        let value = match token.as_str() {
            "ноль" | "нуль" => Some(0.0),
            "один" | "одна" | "одно" | "одного" | "одну" => Some(1.0),
            "два" | "две" | "двух" | "двое" | "двоих" => Some(2.0),
            "три" | "трех" | "трёх" | "трое" | "троих" => Some(3.0),
            "четыре" | "четырех" | "четырёх" | "четверо" | "четверых" => Some(4.0),
            "пять" | "пяти" | "пятеро" | "пятерых" => Some(5.0),
            "шесть" | "шести" | "шестеро" | "шестерых" => Some(6.0),
            "семь" | "семи" | "семерых" | "семерым" => Some(7.0), "восемь" | "восьми" | "восьмерых" | "восьмерым" => Some(8.0),
            "девять" | "девяти" | "девятерых" | "девятерым" => Some(9.0), "десять" | "десяти" | "десятерых" | "десятерым" => Some(10.0),
            "одиннадцать" => Some(11.0), "двенадцать" => Some(12.0),
            "тринадцать" => Some(13.0), "четырнадцать" => Some(14.0),
            "пятнадцать" => Some(15.0), "шестнадцать" => Some(16.0),
            "семнадцать" => Some(17.0), "восемнадцать" => Some(18.0),
            "девятнадцать" => Some(19.0), "двадцать" => Some(20.0),
            "тридцать" => Some(30.0), "сорок" => Some(40.0),
            "пятьдесят" => Some(50.0), "шестьдесят" => Some(60.0),
            "семьдесят" => Some(70.0), "восемьдесят" => Some(80.0),
            "девяносто" => Some(90.0), "сто" => Some(100.0),
            "двести" => Some(200.0), "триста" => Some(300.0),
            "четыреста" => Some(400.0), "пятьсот" => Some(500.0),
            "шестьсот" => Some(600.0), "семьсот" => Some(700.0),
            "восемьсот" => Some(800.0), "девятьсот" => Some(900.0),
            "полтора" | "полторы" => Some(1.5),
            "тысяча" | "тысячи" | "тысяч" | "тыс" => {
                let multiplier = if current == 0.0 { 1.0 } else { current };
                total += multiplier * 1_000.0; current = 0.0; found = true; i += 1; continue;
            }
            "миллион" | "миллиона" | "миллионов" | "млн" => {
                let multiplier = if current == 0.0 { 1.0 } else { current };
                total += multiplier * 1_000_000.0; current = 0.0; found = true; i += 1; continue;
            }
            _ => None,
        };
        if let Some(n) = value { current += n; found = true; }
        i += 1;
    }
    if found { Some(total + current) } else { None }
}

#[cfg(test)]
mod tests {
    use super::parse_split_command;

    #[test]
    fn parses_russian_split_command() {
        assert_eq!(parse_split_command("раздели миллион рублей на троих"), Some((1_000_000.0, 3)));
        assert_eq!(parse_split_command("подели 1 500 000 на 3"), Some((1_500_000.0, 3)));
        assert_eq!(parse_split_command("подели 12 500 000 на 5"), Some((12_500_000.0, 5)));
        assert_eq!(parse_split_command("подели 999 000 на троих"), Some((999_000.0, 3)));
        assert_eq!(parse_split_command("разделить полтора миллиона на четверых"), Some((1_500_000.0, 4)));
        assert_eq!(parse_split_command("посчитай 2 млн на двух"), Some((2_000_000.0, 2)));
        assert_eq!(parse_split_command("раздели пять рублей пятьдесят копеек на двоих"), Some((5.5, 2)));
        assert_eq!(parse_split_command("раздели 10 рублей на двоих"), Some((10.0, 2)));
        assert_eq!(parse_split_command("раздели 600 рублей на шестерых"), Some((600.0, 6)));
        assert_eq!(parse_split_command("раздели 700 рублей на семерых"), Some((700.0, 7)));
        assert_eq!(parse_split_command("раздели 800 рублей на восьмерых"), Some((800.0, 8)));
        assert_eq!(parse_split_command("раздели 900 рублей на девятерых"), Some((900.0, 9)));
        assert_eq!(parse_split_command("раздели 1000 рублей на десятерых"), Some((1000.0, 10)));
        assert_eq!(parse_split_command("раздели 1,5 млн на троих"), Some((1_500_000.0, 3)));
        assert_eq!(parse_split_command("подели 1 000 рублей 05 копеек на одного"), Some((1000.05, 1)));
    }

    #[test]
    fn ignores_non_split_commands() {
        assert_eq!(parse_split_command("открой карту"), None);
    }
}
