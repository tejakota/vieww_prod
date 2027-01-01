package dev.vieww.cheyi;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.speech.ModelDownloadListener;
import android.speech.RecognitionListener;
import android.speech.RecognitionSupport;
import android.speech.RecognitionSupportCallback;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.Executor;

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
    /** The language it was last asked to hear. */
    private static String asked;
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

    /**
     * "yes" or "no", and "outside" after either where the phone has its usual
     * service too, which may be used only once the person has said so.
     */
    static String canHear(Context context, boolean usual) {
        boolean here = Build.VERSION.SDK_INT >= 31 && SpeechRecognizer.isOnDeviceRecognitionAvailable(context);
        boolean there = SpeechRecognizer.isRecognitionAvailable(context);
        // Said yes to, it is used even where the phone has its own: that one
        // may have no English.
        how = usual && there ? 2 : here ? 1 : 0;
        return (how != 0 ? "yes" : "no") + (there ? " outside" : "");
    }

    static boolean ready() {
        return how != 0;
    }

    static void listen(final Activity activity) {
        quiet();
        state = "wait";
        words = "";
        loud = 0;
        final Context context = activity.getApplicationContext();
        activity.runOnUiThread(new Runnable() {
            @Override public void run() {
                if (recogniser != null) recogniser.destroy();
                recogniser = how == 1 && Build.VERSION.SDK_INT >= 31
                    ? SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
                    : SpeechRecognizer.createSpeechRecognizer(context);
                recogniser.setRecognitionListener(new Ears());
                tried = 0;
                asked = null;
                if (how == 1 && known == null && Build.VERSION.SDK_INT >= 33) Tongues.find(context, recogniser);
                else start(known != null && how == 1 ? known : ENGLISH[0]);
            }
        });
    }

    // Which English. A phone has one or two of them, and asked for another it
    // refuses rather than makes do.

    private static final String[] ENGLISH = kinds();
    /** The one this phone has, once that is known. */
    private static volatile String known;
    /** How many of ENGLISH were refused, this time. */
    private static int tried;
    /** How much of one has been downloaded, in percent; -1 for none on its way. */
    private static volatile int fetched = -1;

    /** The phone's own kind first, then India's, and the ones most phones have. */
    private static String[] kinds() {
        LinkedHashSet<String> all = new LinkedHashSet<>();
        Locale own = Locale.getDefault();
        if (own.getLanguage().equals("en") && !own.getCountry().isEmpty()) all.add("en-" + own.getCountry());
        all.addAll(Arrays.asList("en-IN", "en-US", "en-GB"));
        return all.toArray(new String[0]);
    }

    private static Intent asking(String tongue) {
        return new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            // The usual one is used where there is nothing on the phone: told
            // to stay on it, it would refuse as well.
            .putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, how == 1)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, tongue)
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            // Somebody upset stops for breath: that is not the end.
            .putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 2200);
    }

    /** On the main thread. */
    private static void start(String tongue) {
        asked = tongue;
        if (recogniser != null) recogniser.startListening(asking(tongue));
    }

    /** `asked` was refused: the next kind, or none of them. */
    private static void refused(boolean canFetch) {
        known = null;
        while (tried < ENGLISH.length) {
            final String next = ENGLISH[tried++];
            if (!next.equals(asked)) {
                final SpeechRecognizer with = recogniser;
                // Not from inside its own refusal.
                new Handler(Looper.getMainLooper()).post(new Runnable() {
                    @Override public void run() { if (with == recogniser && state.equals("wait")) start(next); }
                });
                return;
            }
        }
        if (canFetch && how == 1 && Build.VERSION.SDK_INT >= 33) Tongues.fetch(recogniser, "en-US");
        state = fetched >= 0 ? "fail:fetching " + fetched : "fail:language";
    }

    /** What the phone has of languages, for Android 13 and later. */
    private static final class Tongues {
        private static final Executor HERE = new Executor() {
            private final Handler main = new Handler(Looper.getMainLooper());
            @Override public void execute(Runnable what) { main.post(what); }
        };

        /** The English in `all`: the kind wanted most, or any. */
        private static String english(List<String> all) {
            for (String want : ENGLISH) for (String has : all) if (has.replace('_', '-').equalsIgnoreCase(want)) return has;
            for (String has : all) if (has.toLowerCase(Locale.ROOT).startsWith("en")) return has;
            return null;
        }

        static void find(Context context, final SpeechRecognizer with) {
            with.checkRecognitionSupport(asking(ENGLISH[0]), HERE, new RecognitionSupportCallback() {
                @Override public void onSupportResult(RecognitionSupport has) {
                    if (gone(with)) return;
                    String here = english(has.getInstalledOnDeviceLanguages());
                    String could = english(has.getSupportedOnDeviceLanguages());
                    if (here != null) {
                        known = here;
                        fetched = -1;
                        start(here);
                    } else if (english(has.getPendingOnDeviceLanguages()) != null) {
                        state = "fail:fetching " + Math.max(0, fetched);
                    } else if (could != null) {
                        fetch(with, could);
                        state = "fail:fetching " + Math.max(0, fetched);
                    } else {
                        start(ENGLISH[0]);
                    }
                }
                /** It cannot say: ask for one, and see. */
                @Override public void onError(int error) {
                    if (!gone(with)) start(ENGLISH[0]);
                }
            });
            // Or it says nothing at all.
            new Handler(Looper.getMainLooper()).postDelayed(new Runnable() {
                @Override public void run() { if (!gone(with)) start(ENGLISH[0]); }
            }, 2500);
        }

        /** Answered already, or no longer wanted. */
        private static boolean gone(SpeechRecognizer with) {
            return with != recogniser || asked != null || !state.equals("wait");
        }

        static void fetch(SpeechRecognizer with, final String tongue) {
            if (with == null) return;
            if (Build.VERSION.SDK_INT < 34) {
                with.triggerModelDownload(asking(tongue));
                return;
            }
            if (fetched >= 0) return;
            fetched = 0;
            with.triggerModelDownload(asking(tongue), HERE, new ModelDownloadListener() {
                @Override public void onProgress(int percent) { fetched = percent; }
                @Override public void onSuccess() { fetched = -1; known = tongue; }
                /** For when there is Wi-Fi, or the phone is charging. */
                @Override public void onScheduled() { fetched = 0; }
                @Override public void onError(int error) { fetched = -1; }
            });
        }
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
                case 13: refused(true); break;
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
            int score = v.getQuality() + (v.getLocale().getCountry().equals(ENGLISH[0].substring(3)) ? 1000 : 0);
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
