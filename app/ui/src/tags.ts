/**
 * Patterns of the AprilTags 1 to 32 of the family 36h11, which are on the field. The numbers and the order of the cells are
 * from https://github.com/AprilRobotics/apriltag/blob/master/tag36h11.c with this licence (BSD-2-Clause):
 *
 * Copyright (C) 2013-2016, The Regents of The University of Michigan.
 * All rights reserved.
 * This software was developed in the APRIL Robotics Lab under the
 * direction of Edwin Olson, ebolson@umich.edu. This software may be
 * available under alternative licensing terms; contact the address above.
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 * The views and conclusions contained in the software and documentation are those
 * of the authors and should not be interpreted as representing official policies,
 * either expressed or implied, of the Regents of The University of Michigan.
 */
const CODES = [
  "dda664ca7", "dc4a1c821", "e17b470e9", "ef91d01b1", "f429cdd73", "05da29225", "1106cba43", "223bed79d",
  "21f51213c", "33eb19ca6", "3f76eb0f8", "469a97414", "45dcfe0b0", "4a6465f72", "51801db96", "5eb946b4e",
  "68a7cc2ec", "6f0ba2652", "78765559d", "87b83d129", "86cc4a5c5", "8b64df90f", "9c577b611", "a3810f2f5",
  "af4d75b83", "b59a03fef", "bb1096f85", "d1b92fc76", "d0dd509d2", "e2cfda160", "2ff497c63", "47240671b",
];
const X = "123452343666665554654325434111112223";
const Y = "111112223123452343666665554654325434";

/** Ten rows of ten cells with the white border; true is white */
export function tag(id: number): boolean[][] {
  const code = BigInt(`0x${CODES[id - 1] ?? "0"}`);
  const cells = Array.from({ length: 10 }, (_, y) => Array.from({ length: 10 }, (_, x) => !x || !y || x === 9 || y === 9));
  for (let i = 0; i < 36; i++) cells[+Y[i]! + 1]![+X[i]! + 1] = ((code >> BigInt(35 - i)) & 1n) === 1n;
  return cells;
}
