"""Builds Mirai's soft UI sound set from the sound library: trims the silent lead, shortens long tails
with a smooth fade, softens harsh highs, and levels every sound to a gentle loudness. Writes WAV files
(no MP3 encoder delay, so a sound starts the moment it is played)."""
import subprocess
import sys
from pathlib import Path

import numpy as np
import soundfile

RATE = 44100

# event file name: (source, longest ms, fade-out ms, loudness target RMS dB, peak ceiling dB)
SOUND_PLAN = {
    "select": ("Quick_Confirm_Click_Pop.mp3", 120, 40, -30, -12),
    "copied": ("Character_Select_Confirm_Tap_Sound_2.mp3", 160, 60, -29, -11),
    "sent": ("Soft_Message_Sent_Confirmation_Click.mp3", 420, 160, -27, -9),
    "reply_started": ("Subtle_Notification_Pop_With_Reverb_2.mp3", 260, 120, -32, -14),
    "reply_done": ("a-calming-futuristic-success-chime-sound_v3.mp3", 1100, 450, -25, -7),
    "attention": ("Low_Volume_Alert_Message_Ping.mp3", 700, 260, -24, -7),
    "success": ("Short_Success_Chime_UI_Tone_2.mp3", 1000, 420, -26, -8),
    "error": ("Minimal_Input_Error_Rejected_Beep.mp3", 260, 110, -25, -8),
    "menu_open": ("Expanding_UI_Panel_Pop_2.mp3", 380, 180, -31, -12),
    "toggle": ("a-sleek-ui-toggle-switch-sound_v2.mp3", 220, 90, -29, -11),
    "new_thread": ("Soft_UI_Button_Click.mp3", 650, 280, -30, -12),
    "remove": ("App_Collapse_UI_Sound.mp3", 300, 120, -28, -10),
    "mic_start": ("a-soft-beep-for-selecting-ui_v3.mp3", 220, 90, -30, -12),
    # Google Material Design sound resources (CC BY 4.0): soft sounds made for product UI.
    "mic_stop": ("material/ui_tap-variant-03.wav", 160, 70, -32, -14),
    "dictation_done": ("material/ui_unlock.mp3", 400, 160, -30, -12),
    "panel_open": ("Expanding_UI_Panel_Pop.mp3", 420, 180, -33, -15),
    "panel_close": ("Expanding_UI_Panel_Pop.mp3", 420, 180, -33, -15),
    "tab_switch": ("material/ui_tap-variant-01.wav", 120, 50, -35, -17),
    "dialog_open": ("material/navigation_forward-selection.wav", 320, 150, -32, -14),
    "confirm": ("material/state-change_confirm-down.mp3", 420, 180, -30, -12),
    "delete": ("material/navigation_backward-selection.wav", 320, 150, -31, -13),
}

LEAD_THRESHOLD_DB = -42.0
PRE_ROLL_MS = 2


def decode(path: Path) -> np.ndarray:
    filters = "highpass=f=90,lowpass=f=9500"
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-af", filters, "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        capture_output=True,
        check=True,
    ).stdout
    return np.frombuffer(raw, dtype=np.float32).astype(np.float64)


def trim_lead(samples: np.ndarray) -> np.ndarray:
    peak = np.abs(samples).max()
    threshold = peak * 10 ** (LEAD_THRESHOLD_DB / 20)
    first_audible = int(np.argmax(np.abs(samples) > threshold))
    start = max(0, first_audible - RATE * PRE_ROLL_MS // 1000)
    return samples[start:]


def shorten_with_fade(samples: np.ndarray, longest_ms: int, fade_ms: int) -> np.ndarray:
    end = min(samples.size, RATE * longest_ms // 1000)
    body = samples[:end].copy()
    fade_length = min(body.size, RATE * fade_ms // 1000)
    fade = 0.5 * (1 + np.cos(np.linspace(0, np.pi, fade_length)))
    body[-fade_length:] *= fade
    attack_length = min(body.size, RATE * 2 // 1000)
    body[:attack_length] *= np.linspace(0, 1, attack_length)
    return body


def level(samples: np.ndarray, rms_target_db: float, peak_ceiling_db: float) -> np.ndarray:
    rms_db = 20 * np.log10(max(np.sqrt(np.mean(samples**2)), 1e-9))
    peak_db = 20 * np.log10(max(np.abs(samples).max(), 1e-9))
    gain_db = min(rms_target_db - rms_db, peak_ceiling_db - peak_db)
    return samples * 10 ** (gain_db / 20)


def main() -> None:
    library, output = Path(sys.argv[1]), Path(sys.argv[2])
    output.mkdir(parents=True, exist_ok=True)
    for event, (source, longest_ms, fade_ms, rms_db, peak_db) in SOUND_PLAN.items():
        samples = level(shorten_with_fade(trim_lead(decode(library / source)), longest_ms, fade_ms), rms_db, peak_db)
        target = output / f"{event}.wav"
        soundfile.write(str(target), samples.astype(np.float32), RATE, subtype="PCM_16")
        final_peak = 20 * np.log10(np.abs(samples).max())
        final_rms = 20 * np.log10(np.sqrt(np.mean(samples**2)))
        print(f"{event:14} {source:52} {samples.size * 1000 // RATE:5} ms  peak {final_peak:6.1f}  rms {final_rms:6.1f}  {target.stat().st_size // 1024} KB")


main()
