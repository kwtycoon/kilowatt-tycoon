package com.kwtycoon.runtime;

import com.google.gson.JsonElement;
import com.kwtycoon.contract.Contract;
import com.kwtycoon.contract.PollResponse;
import java.time.Instant;

/**
 * The browser game surface. The application authenticates each tab and issues
 * a unique opaque token. Return a reply only to the requesting tab.
 */
public final class Players {
    private record Session(String token, long nowMs) {}

    private final Reactor reactor;
    private final String compatibility;

    Players(Reactor reactor) {
        this.reactor = reactor;
        var manifest = reactor.read("compatibility").getAsJsonObject();
        if (!Contract.supports(manifest.get("interface").getAsInt(), manifest.get("tick_hz").getAsInt())) {
            throw new IllegalStateException("The company and embedding contract disagree");
        }
        compatibility = manifest.toString();
    }

    /** Compare all four fields to the loaded game before issuing a token. */
    public String compatibilityJson() {
        return compatibility;
    }

    public void join(String token, Instant now) {
        reactor.call("join", new Session(token, now.toEpochMilli()));
    }

    /** Pass the game's PollRequest JSON unchanged. The guest validates every intent. */
    public PollResponse poll(String token, Instant now, String request) {
        return Json.CODEC.fromJson(submit(token, now, request), PollResponse.class);
    }

    /** Preserve null and absent fields exactly as the browser protocol specifies. */
    public String pollJson(String token, Instant now, String request) {
        return submit(token, now, request).toString();
    }

    private JsonElement submit(String token, Instant now, String request) {
        var poll = Json.CODEC.toJsonTree(new Session(token, now.toEpochMilli())).getAsJsonObject();
        // Preserve explicit nulls in the player's document. Only Rust may
        // decide whether a field is absent, valid or unrecognized.
        poll.add("request", Json.parse(request));
        return reactor.call("poll", poll);
    }

    public void leave(String token) {
        reactor.call("leave", token);
    }
}
