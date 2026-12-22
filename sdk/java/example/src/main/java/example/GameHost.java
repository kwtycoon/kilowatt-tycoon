package example;

import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.kwtycoon.contract.*;
import com.kwtycoon.runtime.Company;
import com.kwtycoon.runtime.Players;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.time.Instant;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/** Private pipe for examples/connected/native.mjs. The page server issues tab tokens. */
public final class GameHost {
    private static JsonElement handle(Players players, String line) {
        var request = JsonParser.parseString(line);
        if (request.isJsonPrimitive() && request.getAsString().equals("compatibility")) {
            return JsonParser.parseString(players.compatibilityJson());
        }
        var call = request.getAsJsonObject();
        if (call.size() != 1) throw new IllegalArgumentException("Expected one call");
        var method = call.keySet().iterator().next();
        var data = call.getAsJsonObject(method);
        var token = data.get("token").getAsString();
        var now = Instant.now();
        switch (method) {
            case "join" -> players.join(token, now);
            case "poll" -> {
                return JsonParser.parseString(players.pollJson(token, now, data.get("request").toString()));
            }
            case "leave" -> players.leave(token);
            default -> throw new IllegalArgumentException("Unknown player request");
        }
        return JsonNull.INSTANCE;
    }

    public static void main(String[] args) throws Exception {
        var timer = Executors.newSingleThreadScheduledExecutor();
        try (var company = Company.builder().networkId("native")
                .site(new SiteConfig(23, Layout.EXPRESS).withTrafficProfile(TrafficProfile.ACCELERATED))
                .site(new SiteConfig(41, Layout.EDISON).withTrafficProfile(TrafficProfile.ACCELERATED))
                .live()) {
            var wake = timer.scheduleWithFixedDelay(() -> company.wake(Instant.now()), 0, 100, TimeUnit.MILLISECONDS);
            var input = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
            for (String line; (line = input.readLine()) != null; ) {
                if (wake.isDone()) wake.get();
                var result = new JsonObject();
                try {
                    result.add("Ok", handle(company.players(), line));
                } catch (IllegalArgumentException e) {
                    result.addProperty("Err", e.getMessage());
                }
                System.out.println(result);
            }
        } finally {
            timer.shutdownNow();
        }
    }
}
