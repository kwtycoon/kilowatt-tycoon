package com.kwtycoon.contract;

/** The exact, case-sensitive spelling of a choice in the shared JSON contract. */
public interface WireValue {
    String wireName();

    static <E extends Enum<E> & WireValue> E parse(Class<E> type, String value) {
        for (E choice : type.getEnumConstants()) {
            if (choice.wireName().equals(value)) return choice;
        }
        throw new IllegalArgumentException("Unknown " + type.getSimpleName() + " value " + value);
    }
}
