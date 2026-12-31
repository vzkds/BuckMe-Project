package br.buckme.app;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import android.util.Log;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** The connection string, encrypted with a key that never leaves the Android keystore. */
final class Vault {
    // These names are already on the phones: changing one would forget the saved connection.
    private static final String KEY_ALIAS = "buckme-conexao";
    private static final String STORE = "cofre";
    private static final String IV = "iv";
    private static final String TEXT = "texto";

    private static final String CIPHER = "AES/GCM/NoPadding";

    private Vault() {}

    private static SharedPreferences store(Context context) {
        return context.getSharedPreferences(STORE, Context.MODE_PRIVATE);
    }

    private static SecretKey key() throws Exception {
        KeyStore keystore = KeyStore.getInstance("AndroidKeyStore");
        keystore.load(null);
        SecretKey key = (SecretKey) keystore.getKey(KEY_ALIAS, null);
        if (key != null) return key;
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build());
        return generator.generateKey();
    }

    static String read(Context context) {
        String iv = store(context).getString(IV, null), text = store(context).getString(TEXT, null);
        if (iv == null || text == null) return null;
        try {
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)));
            return new String(cipher.doFinal(Base64.decode(text, Base64.NO_WRAP)), StandardCharsets.UTF_8);
        } catch (Exception e) {
            // the key was lost: the user pastes the connection string again
            Log.w("BuckMe", "vault: " + e.getClass().getSimpleName());
            return null;
        }
    }

    /** An empty text forgets the connection. */
    static void save(Context context, String connection) {
        if (connection.isEmpty()) {
            store(context).edit().clear().commit();
            return;
        }
        try {
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.ENCRYPT_MODE, key());
            byte[] text = cipher.doFinal(connection.getBytes(StandardCharsets.UTF_8));
            store(context).edit()
                    .putString(IV, Base64.encodeToString(cipher.getIV(), Base64.NO_WRAP))
                    .putString(TEXT, Base64.encodeToString(text, Base64.NO_WRAP))
                    .commit();
        } catch (Exception e) {
            Log.w("BuckMe", "vault: " + e.getClass().getSimpleName());
        }
    }
}
