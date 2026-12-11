import { configure } from "@testing-library/react";

// The slower Intel macOS CI runner needs more than the 1s default for DOM
// queries under parallel test load.
configure({ asyncUtilTimeout: 5000 });
