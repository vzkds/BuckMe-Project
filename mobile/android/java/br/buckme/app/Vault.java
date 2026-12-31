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
    private static final String STORE = "vault", KEY_ALIAS = "buckme-connection", IV = "iv", TEXT = "text";
    // What 1.0 used. Whatever is still there moves to the names above.
    private static final String OLD_STORE = "cofre", OLD_KEY_ALIAS = "buckme-conexao", OLD_TEXT = "texto";

    private static final String CIPHER = "AES/GCM/NoPadding";

    private Vault() {}

    private static SharedPreferences store(Context context) {
        return context.getSharedPreferences(STORE, Context.MODE_PRIVATE);
    }

    private static KeyStore keystore() throws Exception {
        KeyStore keystore = KeyStore.getInstance("AndroidKeyStore");
        keystore.load(null);
        return keystore;
    }

    private static SecretKey key() throws Exception {
        SecretKey key = (SecretKey) keystore().getKey(KEY_ALIAS, null);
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
        try {
            String connection = decrypt(store(context), TEXT, KEY_ALIAS);
            return connection != null ? connection : moveOld(context);
        } catch (Exception e) {
            // the key was lost: the user pastes the connection string again
            Log.w("BuckMe", "vault: " + e.getClass().getSimpleName());
            return null;
        }
    }

    private static String decrypt(SharedPreferences from, String textName, String alias) throws Exception {
        String iv = from.getString(IV, null), text = from.getString(textName, null);
        SecretKey key = (SecretKey) keystore().getKey(alias, null);
        if (iv == null || text == null || key == null) return null;
        Cipher cipher = Cipher.getInstance(CIPHER);
        cipher.init(Cipher.DECRYPT_MODE, key, new GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)));
        return new String(cipher.doFinal(Base64.decode(text, Base64.NO_WRAP)), StandardCharsets.UTF_8);
    }

    /** The connection saved by 1.0 changes place, and the old one only goes away after the new one was read back. */
    private static String moveOld(Context context) throws Exception {
        SharedPreferences old = context.getSharedPreferences(OLD_STORE, Context.MODE_PRIVATE);
        String connection = decrypt(old, OLD_TEXT, OLD_KEY_ALIAS);
        if (connection == null) return null;
        save(context, connection);
        if (connection.equals(decrypt(store(context), TEXT, KEY_ALIAS))) {
            old.edit().clear().commit();
            keystore().deleteEntry(OLD_KEY_ALIAS);
        }
        return connection;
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
