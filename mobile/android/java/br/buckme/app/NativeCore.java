package br.buckme.app;

/** The Rust core (mobile/src/android.rs). */
final class NativeCore {
    static {
        System.loadLibrary("buckme");
    }

    private NativeCore() {}

    static native void open(String folder, String vault, String language);

    static native String call(String request);

    static native String vaultChanged();
}
