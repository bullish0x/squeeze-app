package life.tanggang.squeeze.privateapp;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import org.json.JSONArray;
import org.json.JSONObject;

/** Synchronous, lease-bound API for one matching-only account. Call on an IO thread. */
public final class Hub {
    private static final String NEXT = "/v1/jobs/next";
    private static final String KEY = "squeeze.membership.v1";
    private final SharedPreferences prefs;
    private final String origin;

    public static final class ApiError extends IOException {
        public final int status, retryAfter;
        ApiError(int status, int retryAfter) {
            super(status == 401 ? "This key no longer works. Join again with a new code, or restore a recovery code." :
                  status == 403 ? "Join code rejected or matching is closed." :
                  status == 409 ? "The lease or request is no longer valid." :
                  status == 429 ? "Too many requests. Wait before trying again." :
                  "Hub request failed (" + status + ").");
            this.status = status;
            this.retryAfter = retryAfter;
        }
    }

    public Hub(Context context, String baseUrl) {
        boolean test = context.getPackageName().endsWith(".test");
        String expected = test ? "http://127.0.0.1:18791" : "https://gpu.tanggang.life";
        if (!expected.equals(baseUrl))
            throw new IllegalArgumentException("Unsupported Hub address");
        origin = baseUrl;
        prefs = context.getSharedPreferences("private_membership", Context.MODE_PRIVATE);
    }

    private SecretKey key(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        SecretKey key = (SecretKey)store.getKey(KEY, null);
        if (key != null) return key;
        if (!create) throw new IOException("Membership key unavailable. Please join again.");
        KeyGenerator gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        gen.init(new KeyGenParameterSpec.Builder(KEY,
                KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return gen.generateKey();
    }

    public boolean joined() { return prefs.contains("token") && prefs.contains("iv"); }

    public void forget() {
        prefs.edit().clear().apply();
        try {
            KeyStore store = KeyStore.getInstance("AndroidKeyStore");
            store.load(null);
            store.deleteEntry(KEY);
        } catch (Exception ignored) { /* The local ciphertext is already detached. */ }
    }

    private String token() throws Exception {
        if (!joined()) throw new ApiError(401, 0);
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key(false),
                new GCMParameterSpec(128, Base64.decode(prefs.getString("iv", ""), Base64.NO_WRAP)));
        cipher.updateAAD(origin.getBytes(StandardCharsets.UTF_8));
        return id(new String(cipher.doFinal(Base64.decode(prefs.getString("token", ""), Base64.NO_WRAP)),
                StandardCharsets.UTF_8));
    }

    private static String id(String value) throws IOException {
        if (value == null || !value.matches("[a-zA-Z0-9_-]{1,100}")) throw new IOException("Invalid identifier");
        return value;
    }

    /** The newest published version, from the Hub's public endpoint. Sends no key. */
    public String latestVersion() throws Exception {
        return request("/v1/app", null, null, false).getString("version");
    }

    public boolean pendingRestore() { return prefs.getBoolean("restoring", false); }

    public JSONObject pair(JSONObject data) throws Exception {
        return request("/v1/pair",data,null,true);
    }

    public String issueRecovery() throws Exception {
        String code = request("/v1/recovery/issue",new JSONObject(),null,true).getString("code");
        if (!code.matches("SQZR-[0-9A-F]{32}")) throw new IOException("Unexpected recovery code.");
        return code;
    }

    // Persist the new credential before redemption. Never save the single-use code.
    public void restore(String code) throws Exception {
        boolean retry = joined() && pendingRestore();
        if (joined() && !retry) throw new IOException("Already joined.");
        if (!code.matches("SQZR-[0-9A-F]{32}")) throw new IOException("Check the recovery code.");
        String secret;
        if (retry) {
            try { me(); return; }
            catch (ApiError e) { if (e.status != 401) throw e; }
            secret = token();
        } else {
            byte[] random = new byte[32];
            new java.security.SecureRandom().nextBytes(random);
            secret = Base64.encodeToString(random, Base64.NO_WRAP | Base64.URL_SAFE | Base64.NO_PADDING);
            save(secret,true);
        }
        try {
            JSONObject result = request("/v1/recovery/restore",new JSONObject().put("mode","browser")
                    .put("hardware",new JSONObject()).put("code",code).put("new_token",secret),null,false);
            if (!secret.equals(result.optString("token"))) throw new IOException("Unconfirmed transfer.");
            prefs.edit().remove("restoring").apply();
        } catch (ApiError e) {
            if (!retry && e.status >= 400 && e.status < 500 && e.status != 408) forget();
            throw e;
        }
    }

    public JSONObject join(String code) throws Exception {
        if (joined()) throw new IOException("Already joined.");
        String invite = id(code.trim());
        if (invite.length() > 64) throw new IOException("Check the join code.");
        JSONObject registration = request("/v1/register", new JSONObject()
                .put("mode","browser").put("hardware",new JSONObject()).put("name","").put("invite",invite),
                null, false);
        save(id(registration.getString("token")),false);
        registration.remove("token");
        return registration;
    }

    private void save(String secret, boolean pending) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE, key(true));
        cipher.updateAAD(origin.getBytes(StandardCharsets.UTF_8));
        byte[] ciphertext = cipher.doFinal(secret.getBytes(StandardCharsets.UTF_8));
        if (!prefs.edit().putBoolean("restoring",pending).putString("iv", Base64.encodeToString(cipher.getIV(), Base64.NO_WRAP))
                .putString("token", Base64.encodeToString(ciphertext, Base64.NO_WRAP)).commit())
            throw new IOException("Could not save membership.");
    }

    public JSONObject next() throws Exception {
        return request(NEXT, new JSONObject().put("archive",true).put("archive_ready",false)
                .put("models",new JSONArray()).put("runners",new JSONArray().put("archive.match"))
                .put("paused",false), null, true);
    }

    public JSONObject result(String jobId, String leaseId, JSONObject output, int seconds) throws Exception {
        String path = "/v1/jobs/" + id(jobId) + "/result";
        JSONObject body = new JSONObject().put("output",output).put("seconds",Math.max(0, Math.min(60,seconds)));
        // Retry ambiguous transport failures once on this exact lease. Never retry a registration or claim.
        try { return request(path, body, id(leaseId), true); }
        catch (ApiError e) { throw e; }
        catch (IOException e) {
            if (Thread.currentThread().isInterrupted()) throw e;
            return request(path, body, id(leaseId), true);
        }
    }

    public void leave(String leaseId) throws Exception {
        JSONObject body = new JSONObject().put("paused",true).put("leave",true);
        if (leaseId != null) body.put("lease_id", id(leaseId));
        request(NEXT, body, null, true);
    }

    public boolean browserOpen() throws Exception {
        return request("/v1/browser/status", null, null, false).getBoolean("open");
    }

    public JSONObject me() throws Exception {
        JSONObject profile = request("/v1/me", null, null, true);
        if (pendingRestore()) prefs.edit().remove("restoring").apply();
        return profile;
    }
    public JSONObject setName(String name) throws Exception {
        return request("/v1/me/name", new JSONObject().put("username",name.trim()), null, true);
    }
    public JSONObject leaderboard() throws Exception {
        return request("/v1/leaderboard?range=week", null, null, false);
    }

    private JSONObject request(String path, JSONObject payload, String lease, boolean auth) throws Exception {
        HttpURLConnection c = (HttpURLConnection)new URL(origin + path).openConnection();
        try {
            c.setConnectTimeout(6000);
            c.setReadTimeout(10000);
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            c.setRequestProperty("Accept","application/json");
            // The version only, as the desktop app sends it.
            c.setRequestProperty("User-Agent","TheSqueeze/" + Build.VERSION + " (Android)");
            if (auth) c.setRequestProperty("Authorization","Bearer " + token());
            if (lease != null) c.setRequestProperty("X-Lease-Id", lease);
            if (payload != null) {
                byte[] bytes = payload.toString().getBytes(StandardCharsets.UTF_8);
                c.setRequestMethod("POST");
                c.setDoOutput(true);
                c.setFixedLengthStreamingMode(bytes.length);
                c.setRequestProperty("Content-Type","application/json");
                try (OutputStream out = c.getOutputStream()) { out.write(bytes); }
            }
            int status = c.getResponseCode();
            if (status != 200) throw new ApiError(status, Math.max(1,c.getHeaderFieldInt("Retry-After",30)));
            try (InputStream in = c.getInputStream(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
                byte[] chunk = new byte[8192];
                int n;
                while ((n = in.read(chunk)) != -1) {
                    if (out.size() + n > 2097152) throw new IOException("Hub response too large.");
                    out.write(chunk,0,n);
                }
                return new JSONObject(out.toString("UTF-8"));
            }
        } finally { c.disconnect(); }
    }
}
