package dev.vieww.cheyi;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;

import java.util.ArrayList;
import java.util.Locale;
import java.util.Set;

/**
 * Hearing and speaking, on the phone or not at all.
 *
 * Hearing uses the recogniser Android guarantees is on the device (12 and
 * later). The ordinary one, which may send sound to a server, is used only
 * where there is no other and the person has said it may be. Speaking uses
 * only voices that do not need a network.
 */
final class Voice {
    private static SpeechRecognizer recogniser;
    private static Intent asked;
    private static volatile String state = "done";
    private static volatile String words = "";
    private static volatile float loud;

    private static TextToSpeech speaker;
    /** 0 being made, 1 can speak, -1 cannot. */
    private static volatile int ready;
    private static volatile boolean speaking;
    private static volatile String waiting;

    private Voice() {}

    // ---- hearing ----------------------------------------------------------------

    /** 0 not at all, 1 on the phone, 2 with its usual service. */
    private static volatile int how;

    /** "yes", "no", or "outside": only with a service nobody has said yes to. */
    static String canHear(Context context, boolean usual) {
        boolean here = Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context);
        boolean there = SpeechRecognizer.isRecognitionAvailable(context);
        how = here ? 1 : usual && there ? 2 : 0;
        return how != 0 ? "yes" : there ? "outside" : "no";
    }

    static boolean ready() {
        return how != 0;
    }

    static void listen(final Activity activity) {
        quiet();
        state = "wait";
        words = "";
        loud = 0;
        activity.runOnUiThread(new Runnable() {
            @Override public void run() {
                if (recogniser != null) recogniser.destroy();
                Context context = activity.getApplicationContext();
                recogniser = how == 1 && Build.VERSION.SDK_INT >= 31
                    ? SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
                    : SpeechRecognizer.createSpeechRecognizer(context);
                recogniser.setRecognitionListener(new Ears());
                asked = new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                    // Even the usual one, on the phone if it can.
                    .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE, language().toLanguageTag())
                    .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                    // Somebody upset stops for breath: that is not the end.
                    .putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 2200);
                recogniser.startListening(asked);
            }
        });
    }

    /** cheyi speaks English; the phone's own kind of it, or India's. */
    private static Locale language() {
        Locale own = Locale.getDefault();
        return own.getLanguage().equals("en") ? own : new Locale("en", "IN");
    }

    /** state|loudness 0..10|words so far. */
    static String heard() {
        return state + "|" + loud + "|" + words.replace('|', ' ');
    }

    /** That is all: answer what was heard. */
    static void finish(Activity activity) {
        activity.runOnUiThread(new Runnable() {
            @Override public void run() { if (recogniser != null) recogniser.stopListening(); }
        });
    }

    /** Forget what was heard. */
    static void cancel(Activity activity) {
        words = "";
        state = "done";
        activity.runOnUiThread(new Runnable() {
            @Override public void run() { if (recogniser != null) recogniser.cancel(); }
        });
    }

    private static final class Ears implements RecognitionListener {
        private void take(Bundle results) {
            ArrayList<String> said = results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
            if (said != null && !said.isEmpty() && said.get(0) != null && !said.get(0).isEmpty()) words = said.get(0);
        }
        @Override public void onPartialResults(Bundle results) { take(results); }
        @Override public void onResults(Bundle results) { take(results); state = "done"; }
        /** What was heard before it went wrong is still what was said. */
        @Override public void onError(int error) {
            switch (error) {
                // Nobody spoke, or nothing that was a word; or it was stopped.
                case SpeechRecognizer.ERROR_NO_MATCH:
                case SpeechRecognizer.ERROR_SPEECH_TIMEOUT:
                case SpeechRecognizer.ERROR_CLIENT: state = "done"; break;
                case SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS: state = "fail:allowed"; break;
                case SpeechRecognizer.ERROR_RECOGNIZER_BUSY: state = "fail:busy"; break;
                case SpeechRecognizer.ERROR_NETWORK:
                case SpeechRecognizer.ERROR_NETWORK_TIMEOUT: state = "fail:network"; break;
                // Language not supported, or not downloaded yet (Android 12 on).
                case 12:
                case 13:
                    state = "fail:language";
                    if (Build.VERSION.SDK_INT >= 33 && recogniser != null && asked != null) recogniser.triggerModelDownload(asked);
                    break;
                default: state = "fail:" + error;
            }
        }
        /** Roughly -2 to 10. */
        @Override public void onRmsChanged(float rms) { loud = Math.max(0f, Math.min(10f, rms)); }
        @Override public void onReadyForSpeech(Bundle params) {}
        @Override public void onBeginningOfSpeech() {}
        @Override public void onBufferReceived(byte[] buffer) {}
        @Override public void onEndOfSpeech() { loud = 0; }
        @Override public void onEvent(int type, Bundle params) {}
    }

    // ---- speaking -----------------------------------------------------------------

    static String say(Activity activity, String text) {
        if (ready < 0 || text.isEmpty()) return "no";
        speaking = true;
        if (speaker == null) {
            waiting = text;
            final Context context = activity.getApplicationContext();
            speaker = new TextToSpeech(context, new TextToSpeech.OnInitListener() {
                @Override public void onInit(int status) { begin(status == TextToSpeech.SUCCESS); }
            });
        } else if (ready == 0) {
            waiting = text;
        } else {
            speak(text);
        }
        return "ok";
    }

    private static void begin(boolean made) {
        android.speech.tts.Voice voice = made ? local() : null;
        if (voice == null || speaker.setVoice(voice) != TextToSpeech.SUCCESS) {
            ready = -1;
            speaking = false;
            return;
        }
        speaker.setSpeechRate(0.96f);
        speaker.setOnUtteranceProgressListener(new UtteranceProgressListener() {
            @Override public void onStart(String id) {}
            @Override public void onDone(String id) { speaking = false; }
            @Override public void onError(String id) { speaking = false; }
        });
        ready = 1;
        String first = waiting;
        waiting = null;
        if (first != null && speaking) speak(first);
    }

    /** The best installed English voice that needs no network; India's first. */
    private static android.speech.tts.Voice local() {
        Set<android.speech.tts.Voice> all = speaker.getVoices();
        if (all == null) return null;
        android.speech.tts.Voice best = null;
        int most = -1;
        for (android.speech.tts.Voice v : all) {
            if (v.isNetworkConnectionRequired() || !v.getLocale().getLanguage().equals("en")) continue;
            if (v.getFeatures() != null && v.getFeatures().contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED)) continue;
            int score = v.getQuality() + (v.getLocale().getCountry().equals(language().getCountry()) ? 1000 : 0);
            if (score > most) {
                most = score;
                best = v;
            }
        }
        return best;
    }

    private static void speak(String text) {
        if (speaker.speak(text, TextToSpeech.QUEUE_FLUSH, null, "cheyi") != TextToSpeech.SUCCESS) speaking = false;
    }

    static boolean saying() {
        return speaking;
    }

    static void quiet() {
        speaking = false;
        waiting = null;
        if (speaker != null && ready == 1) speaker.stop();
    }

    /** On the main thread, from the activity going out of sight. */
    static void stopAll() {
        quiet();
        words = "";
        state = "done";
        if (recogniser != null) recogniser.cancel();
    }
}
