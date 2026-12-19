// SPDX-License-Identifier: GPL-2.0-only WITH Classpath-exception-2.0
package java.lang;

import java.util.Random;

public final class Math {
    private Math() {}

    private static final class RandomNumberGeneratorHolder {
        static final Random randomNumberGenerator = new Random(hostSeedMillis());

        private static native long hostSeedMillis();
    }
}
