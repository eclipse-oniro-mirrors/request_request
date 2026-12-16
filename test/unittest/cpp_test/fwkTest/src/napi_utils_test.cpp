/*
 * Copyright (c) 2026 Huawei Device Co., Ltd.
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#include <cstdint>
#include <string>

#include <gtest/gtest.h>

#include "constant.h"
#include "log.h"
#include "napi_utils.h"

using namespace testing::ext;
using namespace OHOS::Request;
using namespace OHOS::Request::NapiUtils;

namespace {
// Separators copied from CreateBusinessError (napi_utils.cpp): preset text +
// three spaces + why suffix.
constexpr const char *MSG_SEPARATOR = "   ";

// Expected full JS-visible message for each enhanced code: preset text kept
// verbatim (compat contract) + a static why phrase carrying no dynamic data.
struct ErrMsgExpect {
    ExceptionErrorCode code;
    const char *msg;
};

const ErrMsgExpect G_ENHANCED_EXPECTS[] = {
    { E_FILE_IO, "Invalid file or file system error   Path authorization or file operation failed" },
    { E_SERVICE_ERROR, "Task service ability error   Request service unavailable or IPC failed" },
};
} // namespace

class NapiUtilsErrorTest : public testing::Test {
public:
    static void SetUpTestCase(void);
    static void TearDownTestCase(void);
    void SetUp();
    void TearDown();
};

void NapiUtilsErrorTest::SetUpTestCase(void)
{
    // input testSuit setup step，setup invoked before all testCases
}

void NapiUtilsErrorTest::TearDownTestCase(void)
{
    // input testSuit teardown step，teardown invoked after all testCases
}

void NapiUtilsErrorTest::SetUp(void)
{
    // input testCase setup step，setup invoked before each testCase
    testing::UnitTest *test = testing::UnitTest::GetInstance();
    ASSERT_NE(test, nullptr);
    const testing::TestInfo *testInfo = test->current_test_info();
    ASSERT_NE(testInfo, nullptr);
    std::string testCaseName = std::string(testInfo->name());
    REQUEST_HILOGI("[SetUp] %{public}s start", testCaseName.c_str());
    GTEST_LOG_(INFO) << testCaseName.append(" start");
}

void NapiUtilsErrorTest::TearDown(void)
{
    // input testCase teardown step，teardown invoked after each testCase
}

/**
 * @tc.name: ConvertErrorEnhancedCodes001
 * @tc.desc: ConvertError fills a static why phrase for E_FILE_IO and
 *           E_SERVICE_ERROR instead of the empty default
 * @tc.precon: NA
 * @tc.step: 1. Call ConvertError with E_FILE_IO and E_SERVICE_ERROR
 *           2. Inspect err.code and err.errInfo
 * @tc.expect: code passes through unchanged; errInfo equals the static why
 *             phrase defined for the branch
 * @tc.type: FUNC
 * @tc.require: issues#1899
 * @tc.level: Level 1
 */
HWTEST_F(NapiUtilsErrorTest, ConvertErrorEnhancedCodes001, TestSize.Level1)
{
    // errInfo is the why half only; the preset text is prepended by
    // CreateBusinessError and asserted separately by ExactPhrase001.
    struct EnhancedExpect {
        ExceptionErrorCode code;
        const char *why;
    };
    const EnhancedExpect expects[] = { { E_FILE_IO, "Path authorization or file operation failed" },
        { E_SERVICE_ERROR, "Request service unavailable or IPC failed" } };
    for (const auto &expect : expects) {
        ExceptionError err;
        ConvertError(static_cast<int32_t>(expect.code), err);
        EXPECT_EQ(err.code, expect.code);
        EXPECT_EQ(err.errInfo, std::string(expect.why));
    }
}

/**
 * @tc.name: ConvertErrorEnhancedExactPhrase001
 * @tc.desc: The why phrases for enhanced codes are the exact static strings,
 *           so the assembled BusinessError message is deterministic
 * @tc.precon: NA
 * @tc.step: 1. Call ConvertError for E_FILE_IO / E_SERVICE_ERROR
 *           2. Concatenate ErrorCodeToMsg preset text + separator + errInfo
 * @tc.expect: The concatenated message equals the documented full text for
 *             each code (prefix preserved, suffix appended)
 * @tc.type: FUNC
 * @tc.require: issues#1899
 * @tc.level: Level 1
 */
HWTEST_F(NapiUtilsErrorTest, ConvertErrorEnhancedExactPhrase001, TestSize.Level1)
{
    // E_FILE_IO
    ExceptionError fileIoErr;
    ConvertError(static_cast<int32_t>(E_FILE_IO), fileIoErr);
    EXPECT_EQ(fileIoErr.code, E_FILE_IO);
    std::string fileIoFull = std::string(E_FILE_IO_INFO) + MSG_SEPARATOR + fileIoErr.errInfo;
    EXPECT_EQ(fileIoFull, G_ENHANCED_EXPECTS[0].msg);

    // E_SERVICE_ERROR
    ExceptionError serviceErr;
    ConvertError(static_cast<int32_t>(E_SERVICE_ERROR), serviceErr);
    EXPECT_EQ(serviceErr.code, E_SERVICE_ERROR);
    std::string serviceFull = std::string(E_SERVICE_ERROR_INFO) + MSG_SEPARATOR + serviceErr.errInfo;
    EXPECT_EQ(serviceFull, G_ENHANCED_EXPECTS[1].msg);
}

/**
 * @tc.name: ConvertErrorOtherCodesNotLeaked001
 * @tc.desc: Non-enhanced codes keep the default empty errInfo, so their
 *           message shape is unchanged (compat guard)
 * @tc.precon: NA
 * @tc.step: 1. Call ConvertError with E_PERMISSION, E_PARAMETER_CHECK,
 *           E_TASK_NOT_FOUND and an unknown code
 * @tc.expect: code passes through unchanged; errInfo stays empty
 * @tc.type: FUNC
 * @tc.require: issues#1899
 * @tc.level: Level 1
 */
HWTEST_F(NapiUtilsErrorTest, ConvertErrorOtherCodesNotLeaked001, TestSize.Level1)
{
    const int32_t codes[] = { E_PERMISSION, E_PARAMETER_CHECK, E_TASK_NOT_FOUND, 0x7FFFFFF0 };
    for (int32_t code : codes) {
        ExceptionError err;
        ConvertError(code, err);
        EXPECT_EQ(err.code, static_cast<ExceptionErrorCode>(code));
        EXPECT_TRUE(err.errInfo.empty()) << "unexpected why phrase for code " << code;
    }
}

/**
 * @tc.name: ConvertErrorEnhancedNoDynamicPath001
 * @tc.desc: The why phrases are static whitelisted text and never carry a
 *           dynamic path or internal detail (privacy red line)
 * @tc.precon: NA
 * @tc.step: 1. Call ConvertError for the enhanced codes
 *           2. Search errInfo for path-like fragments ("/data", "uri",
 *           "errno", "/proc")
 * @tc.expect: errInfo contains no path-like or diagnostic fragment
 * @tc.type: FUNC
 * @tc.require: issues#1899
 * @tc.level: Level 1
 */
HWTEST_F(NapiUtilsErrorTest, ConvertErrorEnhancedNoDynamicPath001, TestSize.Level1)
{
    const char *forbidden[] = { "/data", "/proc", "uri", "errno", "token", "http" };
    for (const auto &expect : G_ENHANCED_EXPECTS) {
        ExceptionError err;
        ConvertError(static_cast<int32_t>(expect.code), err);
        for (const char *frag : forbidden) {
            EXPECT_EQ(err.errInfo.find(frag), std::string::npos)
                << "privacy red line: " << frag << " leaked into why phrase for code "
                << static_cast<int32_t>(expect.code);
        }
    }
}

/**
 * @tc.name: ConvertErrorRemapBranchesUntouched001
 * @tc.desc: The pre-existing remap branches keep their behaviour, so the
 *           enhancement only adds new branches (regression guard)
 * @tc.precon: NA
 * @tc.step: 1. Call ConvertError with E_UNLOADING_SA, E_IPC_SIZE_TOO_LARGE,
 *           E_MIMETYPE_NOT_FOUND and E_TASK_INDEX_TOO_LARGE
 * @tc.expect: Each maps to the documented target code and phrase
 * @tc.type: FUNC
 * @tc.require: issues#1899
 * @tc.level: Level 1
 */
HWTEST_F(NapiUtilsErrorTest, ConvertErrorRemapBranchesUntouched001, TestSize.Level1)
{
    struct RemapExpect {
        int32_t in;
        ExceptionErrorCode out;
        const char *info;
    };
    const RemapExpect remaps[] = {
        { E_UNLOADING_SA, E_SERVICE_ERROR, "Service ability is quitting." },
        { E_IPC_SIZE_TOO_LARGE, E_SERVICE_ERROR, "Ipc error." },
        { E_MIMETYPE_NOT_FOUND, E_OTHER, "Mimetype not found." },
        { E_TASK_INDEX_TOO_LARGE, E_TASK_NOT_FOUND, "Task index out of range." },
    };
    for (const auto &expect : remaps) {
        ExceptionError err;
        ConvertError(expect.in, err);
        EXPECT_EQ(err.code, expect.out);
        EXPECT_EQ(err.errInfo, std::string(expect.info));
    }
}
